//! Runs Liquidsoap as a child process and keeps the stream up.

use crate::files::{write_atomic, write_playlist};
use crate::icecast::{IcecastClient, IcecastConfig, MountState};
use crate::script::{EVENT_PREFIX, PASSWORD_VARIABLE, liquidsoap_script};
use crate::{Engine, EngineEvent, EngineState, EngineStatus};
use async_trait::async_trait;
use fadrcast_core::{Error, Result};
use std::path::PathBuf;
use std::process::Stdio;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::io::{AsyncBufReadExt, AsyncRead, BufReader};
use tokio::process::{Child, Command};
use tokio::sync::{Mutex, broadcast, mpsc, oneshot, watch};
use tokio::task::JoinHandle;

/// Time left to Liquidsoap to stop by itself before it is killed.
const STOP_TIMEOUT: Duration = Duration::from_secs(8);
/// A process that lived this long was healthy: the next failure is retried at once.
const HEALTHY_AFTER: Duration = Duration::from_secs(60);
const MAX_RETRY_DELAY: Duration = Duration::from_secs(30);

#[derive(Debug, Clone)]
pub struct LiquidsoapConfig {
    /// Program and arguments; the path of the script is added at the end.
    pub command: Vec<String>,
    /// Folder of the generated files. Liquidsoap must be able to read it.
    pub data: PathBuf,
    /// Folder of the music. Liquidsoap must be able to read it.
    pub media: PathBuf,
    pub icecast: IcecastConfig,
    /// How long the stream may take to be reachable after a start.
    pub start_timeout: Duration,
}

pub struct LiquidsoapEngine {
    shared: Arc<Shared>,
    supervisor: Mutex<Option<Supervisor>>,
}

struct Supervisor {
    stop: oneshot::Sender<()>,
    task: JoinHandle<()>,
}

struct Shared {
    config: LiquidsoapConfig,
    icecast: IcecastClient,
    status: watch::Sender<EngineStatus>,
    events: broadcast::Sender<EngineEvent>,
}

impl LiquidsoapEngine {
    pub fn new(config: LiquidsoapConfig) -> Self {
        Self {
            shared: Arc::new(Shared {
                icecast: IcecastClient::new(&config.icecast),
                config,
                status: watch::Sender::new(EngineStatus::default()),
                events: broadcast::Sender::new(64),
            }),
            supervisor: Mutex::new(None),
        }
    }
}

#[async_trait]
impl Engine for LiquidsoapEngine {
    async fn start(&self) -> Result<()> {
        let mut supervisor = self.supervisor.try_lock().map_err(|_| Error::Busy)?;
        if supervisor.as_ref().is_none_or(|running| running.task.is_finished()) {
            self.shared.write_files()?;
            self.shared.set(EngineState::Starting, None);
            self.shared.status.send_modify(|status| status.restarts = 0);
            let (stop, stopped) = oneshot::channel();
            let task = tokio::spawn(supervise(self.shared.clone(), stopped));
            *supervisor = Some(Supervisor { stop, task });
        }
        let mut status = self.shared.status.subscribe();
        let settled = status
            .wait_for(|status| status.state != EngineState::Starting)
            .await
            .map_err(|_| Error::Engine("the engine is gone".into()))?;
        match settled.state {
            EngineState::Running => Ok(()),
            _ => Err(Error::Engine(settled.message.clone().unwrap_or_else(|| "the stream did not start".into()))),
        }
    }

    async fn stop(&self) -> Result<()> {
        let mut supervisor = self.supervisor.try_lock().map_err(|_| Error::Busy)?;
        if let Some(running) = supervisor.take() {
            let _ = running.stop.send(());
            running.task.await.map_err(|e| Error::Engine(format!("the engine did not stop cleanly: {e}")))?;
        }
        self.shared.set(EngineState::Stopped, None);
        Ok(())
    }

    fn status(&self) -> watch::Receiver<EngineStatus> {
        self.shared.status.subscribe()
    }

    fn events(&self) -> broadcast::Receiver<EngineEvent> {
        self.shared.events.subscribe()
    }
}

impl Shared {
    fn script_path(&self) -> PathBuf {
        self.config.data.join("radio.liq")
    }

    fn write_files(&self) -> Result<()> {
        let playlist = self.config.data.join("playlist.m3u");
        let tracks = write_playlist(&self.config.media, &playlist)?;
        write_atomic(&self.script_path(), &liquidsoap_script(&playlist, &self.config.icecast), 0o644)?;
        tracing::info!(tracks, "playlist and Liquidsoap script written");
        Ok(())
    }

    fn set(&self, state: EngineState, message: Option<String>) {
        self.status.send_if_modified(|status| {
            if status.state == state && status.message == message {
                return false;
            }
            match &message {
                Some(message) => tracing::warn!(?state, message, "engine"),
                None => tracing::info!(?state, "engine"),
            }
            status.state = state;
            status.message = message;
            true
        });
    }

    fn spawn(&self) -> Result<Child> {
        let (program, arguments) =
            self.config.command.split_first().ok_or_else(|| Error::Config("the Liquidsoap command is empty".into()))?;
        Command::new(program)
            .args(arguments)
            .arg(self.script_path())
            .env(PASSWORD_VARIABLE, &self.config.icecast.source_password)
            // For a command that runs Liquidsoap in a container, like `bin/liquidsoap-docker`.
            .env("FADRCAST_DATA_PATH", &self.config.data)
            .env("FADRCAST_MEDIA_PATH", &self.config.media)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            // Ctrl+C in a terminal reaches Fadrcast only, which then stops Liquidsoap.
            .process_group(0)
            .kill_on_drop(true)
            .spawn()
            .map_err(|e| Error::Engine(format!("cannot run `{program}`: {e}")))
    }

    /// Why nobody can hear the stream, or `None` when all is well.
    async fn problem(&self) -> Option<String> {
        let mount = &self.config.icecast.mount;
        match self.icecast.mount(mount).await {
            Ok(MountState::Live) => None,
            Ok(MountState::Missing) => Some(format!("Icecast answers, but nothing is streaming on {mount}")),
            Err(Error::Engine(message)) => Some(message),
            Err(error) => Some(error.to_string()),
        }
    }

    /// Watch the mount point for as long as the process lives. Never returns.
    async fn watch_mount(&self) {
        let started = Instant::now();
        let mut live = false;
        let mut failures = 0;
        loop {
            match self.problem().await {
                None => {
                    live = true;
                    failures = 0;
                    self.set(EngineState::Running, None);
                }
                Some(problem) => {
                    failures += 1;
                    // Once live, a single failed check is not an outage.
                    if if live { failures >= 2 } else { started.elapsed() >= self.config.start_timeout } {
                        self.set(EngineState::Error, Some(problem));
                    }
                }
            }
            tokio::time::sleep(if live && failures == 0 { Duration::from_secs(5) } else { Duration::from_secs(1) })
                .await;
        }
    }

    /// Handle a line printed by Liquidsoap. Returns it when it may explain a failure.
    fn read_line(&self, line: String) -> Option<String> {
        if let Some(event) = line.strip_prefix(EVENT_PREFIX) {
            match serde_json::from_str(event) {
                // Nobody listening to the events is fine.
                Ok(track) => drop(self.events.send(EngineEvent::Track(track))),
                Err(error) => tracing::warn!(%error, line, "unreadable event from Liquidsoap"),
            }
            return None;
        }
        tracing::debug!(target: "liquidsoap", "{line}");
        line.to_lowercase().contains("error").then_some(line)
    }

    /// Run Liquidsoap once. `Ok` when asked to stop, `Err` with the reason when it died.
    async fn run(&self, stop: &mut oneshot::Receiver<()>) -> std::result::Result<(), String> {
        let mut child = self.spawn().map_err(|e| match e {
            Error::Engine(message) => message,
            other => other.to_string(),
        })?;
        let (sender, mut lines) = mpsc::channel(256);
        if let Some(output) = child.stdout.take() {
            forward_lines(output, sender.clone());
        }
        if let Some(output) = child.stderr.take() {
            forward_lines(output, sender);
        }
        let mut last_error = None;
        let watcher = self.watch_mount();
        tokio::pin!(watcher);
        let exit = loop {
            tokio::select! {
                Some(line) = lines.recv() => last_error = self.read_line(line).or(last_error),
                exit = child.wait() => break exit,
                // The sender is dropped with the engine: same thing as a stop.
                _ = &mut *stop => {
                    terminate(&mut child).await;
                    return Ok(());
                }
                _ = &mut watcher => {}
            }
        };
        // What it said just before dying is usually the explanation.
        while let Ok(Some(line)) = tokio::time::timeout(Duration::from_millis(500), lines.recv()).await {
            last_error = self.read_line(line).or(last_error);
        }
        let status = exit.map_or_else(|e| e.to_string(), |status| status.to_string());
        Err(match last_error {
            Some(error) => format!("Liquidsoap stopped ({status}): {error}"),
            None => format!("Liquidsoap stopped ({status})"),
        })
    }
}

fn forward_lines(output: impl AsyncRead + Unpin + Send + 'static, sender: mpsc::Sender<String>) {
    tokio::spawn(async move {
        let mut lines = BufReader::new(output).split(b'\n');
        while let Ok(Some(line)) = lines.next_segment().await {
            if sender.send(String::from_utf8_lossy(&line).trim_end().to_owned()).await.is_err() {
                break;
            }
        }
    });
}

async fn supervise(shared: Arc<Shared>, mut stop: oneshot::Receiver<()>) {
    let mut delay = Duration::from_secs(1);
    loop {
        let started = Instant::now();
        let Err(reason) = shared.run(&mut stop).await else { break };
        if started.elapsed() >= HEALTHY_AFTER {
            delay = Duration::from_secs(1);
        }
        shared.set(EngineState::Error, Some(reason));
        tokio::select! {
            _ = tokio::time::sleep(delay) => {}
            _ = &mut stop => break,
        }
        delay = (delay * 2).min(MAX_RETRY_DELAY);
        shared.status.send_modify(|status| status.restarts += 1);
    }
}

/// Ask the process to stop, then kill it if it does not.
async fn terminate(child: &mut Child) {
    if let Some(pid) = child.id().and_then(|id| rustix::process::Pid::from_raw(id as i32)) {
        let _ = rustix::process::kill_process(pid, rustix::process::Signal::TERM);
    }
    if tokio::time::timeout(STOP_TIMEOUT, child.wait()).await.is_err() {
        tracing::warn!("Liquidsoap did not stop by itself: killed");
        let _ = child.kill().await;
    }
}
