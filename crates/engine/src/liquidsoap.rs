// SPDX-License-Identifier: AGPL-3.0-only
//! Runs Liquidsoap as a child process and keeps the stream up.

use crate::control::{Command as ControlCommand, Control};
use crate::files::{silence, write_atomic, write_playlist};
use crate::icecast::{IcecastClient, IcecastConfig, MountState};
use crate::live::{LiveDoor, OpenDoor};
use crate::program::{Kind, LONGEST_WAIT, Program};
use crate::script::{CONTROL_VARIABLE, EVENT_PREFIX, LIVE_PORT_VARIABLE, PASSWORD_VARIABLE, liquidsoap_script};
use crate::{Engine, EngineEvent, EngineState, EngineStatus, Stream, TrackStarted};
use async_trait::async_trait;
use fadrcast_core::{Error, Result};
use serde::Deserialize;
use std::path::PathBuf;
use std::process::Stdio;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};
use tokio::io::{AsyncBufReadExt, AsyncRead, BufReader};
use tokio::process::{Child, Command};
use tokio::sync::{Mutex, broadcast, mpsc, oneshot, watch};
use tokio::task::JoinHandle;
use tracing::Instrument;

/// Time left to Liquidsoap to stop by itself before it is killed.
const STOP_TIMEOUT: Duration = Duration::from_secs(8);
/// A process that lived this long was healthy: the next failure is retried at once.
const HEALTHY_AFTER: Duration = Duration::from_secs(60);
const MAX_RETRY_DELAY: Duration = Duration::from_secs(30);
/// A compilation that takes longer is given up, so that the other engines do not wait for it.
const COMPILE_TIMEOUT: Duration = Duration::from_secs(120);
/// A script Liquidsoap has not compiled yet takes it 450 MB for a few seconds, against 100 once on air.
static COMPILING: Mutex<()> = Mutex::const_new(());

#[derive(Debug, Clone)]
pub struct LiquidsoapConfig {
    /// Program and arguments; the path of the script is added at the end.
    pub command: Vec<String>,
    /// Folder of the generated files, for this engine only. Liquidsoap must be able to read it.
    pub data: PathBuf,
    /// Folder of the music. Liquidsoap must be able to read it.
    pub media: PathBuf,
    pub icecast: IcecastConfig,
    /// Lets people take the air with a broadcasting software.
    pub live: Option<Arc<LiveDoor>>,
    /// Go to the next track after this much silence, and say so. Without it, silence goes unnoticed.
    pub max_silence: Option<Duration>,
    /// How long the stream may take to be reachable after a start.
    pub start_timeout: Duration,
}

#[cfg(test)]
impl LiquidsoapConfig {
    pub(crate) fn for_tests() -> Self {
        Self {
            command: vec!["liquidsoap".into()],
            data: "/data".into(),
            media: "/music".into(),
            icecast: IcecastConfig::for_tests(),
            live: None,
            max_silence: Some(Duration::from_secs(15)),
            start_timeout: Duration::from_secs(1),
        }
    }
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
    program: Arc<dyn Program>,
    commands: mpsc::Sender<ControlCommand>,
    received: Arc<Mutex<mpsc::Receiver<ControlCommand>>>,
    status: watch::Sender<EngineStatus>,
    events: broadcast::Sender<EngineEvent>,
    /// Whether a person has the air.
    live: AtomicBool,
}

impl LiquidsoapEngine {
    pub fn new(config: LiquidsoapConfig, program: Arc<dyn Program>) -> Self {
        let (commands, received) = mpsc::channel(8);
        Self {
            shared: Arc::new(Shared {
                icecast: IcecastClient::new(&config.icecast),
                config,
                program,
                commands,
                received: Arc::new(Mutex::new(received)),
                status: watch::Sender::new(EngineStatus::default()),
                events: broadcast::Sender::new(64),
                live: AtomicBool::new(false),
            }),
            supervisor: Mutex::new(None),
        }
    }
}

#[async_trait]
impl Engine for LiquidsoapEngine {
    async fn start(&self, mut stream: Stream) -> Result<()> {
        let mut supervisor = self.supervisor.try_lock().map_err(|_| Error::Busy)?;
        if supervisor.as_ref().is_none_or(|running| running.task.is_finished()) {
            if self.shared.config.live.is_none() {
                stream.live_mount = None;
            }
            self.shared.write_files(&stream)?;
            self.shared.set(EngineState::Starting, None);
            self.shared.status.send_modify(|status| status.restarts = 0);
            let (stop, stopped) = oneshot::channel();
            // Several engines share the log.
            let span = tracing::info_span!("engine", mount = %stream.mount);
            let task = tokio::spawn(supervise(self.shared.clone(), stream, stopped).instrument(span));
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

    async fn skip(&self) -> Result<()> {
        if self.shared.status.borrow().state != EngineState::Running {
            return Err(Error::Engine("nothing is on air".into()));
        }
        self.shared.commands.try_send(ControlCommand::Skip).map_err(|_| Error::Busy)
    }

    fn cut(&self, at: i64) {
        if self.shared.status.borrow().state == EngineState::Running
            && self.shared.commands.try_send(ControlCommand::Cut(at)).is_err()
        {
            tracing::warn!("too many orders for the engine: the program is not cut");
        }
    }

    fn refresh(&self) {
        if self.shared.status.borrow().state == EngineState::Running {
            // A full queue already holds a refresh or a skip.
            let _ = self.shared.commands.try_send(ControlCommand::Refresh);
        }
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

    fn silence_path(&self) -> PathBuf {
        self.config.data.join("silence.wav")
    }

    fn write_files(&self, stream: &Stream) -> Result<()> {
        // For instance a disk that is not there: better say it than play nothing.
        std::fs::read_dir(&self.config.media)
            .map_err(|e| Error::Config(format!("cannot read {}: {e}", self.config.media.display())))?;
        let backup = self.config.data.join("backup.m3u");
        let tracks = write_playlist(&stream.backup, &backup)?;
        write_atomic(&self.script_path(), liquidsoap_script(&backup, stream, &self.config), 0o644)?;
        write_atomic(&self.silence_path(), silence(LONGEST_WAIT), 0o644)?;
        tracing::info!(tracks, "backup playlist and Liquidsoap script written");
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
            if state != EngineState::Running {
                status.silent = false;
            }
            status.state = state;
            status.message = message;
            true
        });
    }

    fn set_silent(&self, silent: bool) {
        self.status.send_if_modified(|status| {
            if silent {
                tracing::warn!("nothing can be heard on the stream");
            }
            std::mem::replace(&mut status.silent, silent) != silent
        });
    }

    fn command(&self) -> Result<Command> {
        let (program, arguments) =
            self.config.command.split_first().ok_or_else(|| Error::Config("the Liquidsoap command is empty".into()))?;
        let mut command = Command::new(program);
        command
            .args(arguments)
            // For a command that runs Liquidsoap in a container, like `bin/liquidsoap-docker`.
            .env("FADRCAST_DATA_PATH", &self.config.data)
            .env("FADRCAST_MEDIA_PATH", &self.config.media)
            .stdin(Stdio::null())
            // Ctrl+C in a terminal reaches Fadrcast only, which then stops Liquidsoap.
            .process_group(0)
            .kill_on_drop(true);
        Ok(command)
    }

    fn spawn(&self, control: &Control, live: Option<&OpenDoor>) -> Result<Child> {
        self.command()?
            .arg(self.script_path())
            .env(PASSWORD_VARIABLE, &self.config.icecast.source_password)
            .env(CONTROL_VARIABLE, &control.url)
            .env(LIVE_PORT_VARIABLE, live.map(|live| live.port.to_string()).unwrap_or_default())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| Error::Engine(format!("cannot run `{}`: {e}", self.config.command[0])))
    }

    /// Leave the script in the cache of Liquidsoap, one engine at a time: after a restart or an update, all the
    /// stations would otherwise compile at once. A failure is left to the start itself, which says why.
    async fn compile(&self) {
        let _turn = COMPILING.lock().await;
        let Ok(mut command) = self.command() else { return };
        command.arg("--cache-only").arg(self.script_path()).stdout(Stdio::null()).stderr(Stdio::null());
        match tokio::time::timeout(COMPILE_TIMEOUT, command.status()).await {
            Ok(Ok(status)) if status.success() => {}
            Ok(Ok(status)) => tracing::warn!(%status, "the script was not compiled ahead"),
            Ok(Err(error)) => tracing::warn!(%error, "the script was not compiled ahead"),
            Err(_) => tracing::warn!("the script takes too long to compile"),
        }
    }

    /// Why nobody can hear the stream, or `None` when all is well.
    async fn problem(&self, mount: &str) -> Option<String> {
        match self.icecast.mount(mount).await {
            Ok(MountState::Live) => None,
            Ok(MountState::Missing) => Some(format!("Icecast answers, but nothing is streaming on {mount}")),
            Err(Error::Engine(message)) => Some(message),
            Err(error) => Some(error.to_string()),
        }
    }

    /// Watch the mount point for as long as the process lives. Never returns.
    async fn watch_mount(&self, mount: &str) {
        let started = Instant::now();
        let mut live = false;
        let mut failures = 0;
        loop {
            match self.problem(mount).await {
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
        if let Some((_, event)) = line.split_once(EVENT_PREFIX) {
            match parse_event(event) {
                // Nobody listening to the events is fine.
                Some(Report::Event(event)) => {
                    match event {
                        EngineEvent::LiveStarted => self.live.store(true, Ordering::Relaxed),
                        EngineEvent::LiveStopped => self.live.store(false, Ordering::Relaxed),
                        EngineEvent::Track(_) => {}
                    }
                    drop(self.events.send(event));
                }
                Some(Report::Silence(silent)) => self.set_silent(silent),
                None => tracing::warn!(line, "unreadable event from Liquidsoap"),
            }
            return None;
        }
        tracing::debug!(target: "liquidsoap", "{line}");
        line.to_lowercase().contains("error").then_some(line)
    }

    /// Run Liquidsoap once. `Ok` when asked to stop, `Err` with the reason when it died.
    async fn run(&self, stream: &Stream, stop: &mut oneshot::Receiver<()>) -> std::result::Result<(), String> {
        let reason = |error| match error {
            Error::Engine(message) => message,
            other => other.to_string(),
        };
        // Orders given to the previous process make no sense for this one.
        if let Ok(mut received) = self.received.try_lock() {
            while received.try_recv().is_ok() {}
        }
        let control =
            Control::listen(self.program.clone(), self.received.clone(), self.silence_path()).await.map_err(reason)?;
        let live = match (&self.config.live, &stream.live_mount) {
            (Some(door), Some(mount)) => Some(door.open_to(mount).map_err(reason)?),
            _ => None,
        };
        let mut child = self.spawn(&control, live.as_ref()).map_err(reason)?;
        let (sender, mut lines) = mpsc::channel(256);
        if let Some(output) = child.stdout.take() {
            forward_lines(output, sender.clone());
        }
        if let Some(output) = child.stderr.take() {
            forward_lines(output, sender);
        }
        let mut last_error = None;
        self.live.store(false, Ordering::Relaxed);
        let mut silence = tokio::time::interval(self.config.max_silence.unwrap_or(Duration::from_secs(3600)));
        let watcher = self.watch_mount(&stream.mount);
        tokio::pin!(watcher);
        let exit = loop {
            tokio::select! {
                Some(line) = lines.recv() => {
                    let before = self.status.borrow().silent;
                    last_error = self.read_line(line).or(last_error);
                    if self.status.borrow().silent && !before {
                        silence.reset_immediately();
                    }
                }
                // The next track may be silent too: insist. A silent person may have good reasons.
                _ = silence.tick() => {
                    if self.status.borrow().silent && !self.live.load(Ordering::Relaxed) {
                        let _ = self.commands.try_send(ControlCommand::Skip);
                    }
                }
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

/// What the script says.
#[derive(Debug, PartialEq, Eq)]
enum Report {
    Event(EngineEvent),
    Silence(bool),
}

fn parse_event(json: &str) -> Option<Report> {
    #[derive(Deserialize)]
    struct Event {
        event: String,
        id: String,
        origin: String,
        kind: String,
        title: String,
        artist: String,
        path: String,
    }
    // The log of Liquidsoap sometimes continues on the same line.
    let event = serde_json::Deserializer::from_str(json).into_iter::<Event>().next()?.ok()?;
    match event.event.as_str() {
        "track" => Some(Report::Event(EngineEvent::Track(TrackStarted {
            track_id: event.id.parse().ok(),
            origin: event.origin,
            kind: Kind::parse(&event.kind),
            title: event.title,
            artist: Some(event.artist).filter(|artist| !artist.is_empty()),
            path: event.path,
        }))),
        "live_started" => Some(Report::Event(EngineEvent::LiveStarted)),
        "live_stopped" => Some(Report::Event(EngineEvent::LiveStopped)),
        "silence_started" => Some(Report::Silence(true)),
        "silence_stopped" => Some(Report::Silence(false)),
        _ => None,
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

async fn supervise(shared: Arc<Shared>, stream: Stream, mut stop: oneshot::Receiver<()>) {
    let mut delay = Duration::from_secs(1);
    // Once for each start: after a crash the script is already in the cache.
    tokio::select! {
        () = shared.compile() => {}
        _ = &mut stop => return,
    }
    loop {
        let started = Instant::now();
        let Err(reason) = shared.run(&stream, &mut stop).await else { break };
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_event_followed_by_a_log_line_is_read() {
        let line = r#"{"event":"track","id":"7","origin":"","kind":"jingle","title":"T","artist":"","path":"/a.mp3"}2026/12/23 10:41:36 [cross:3] Hi"#;
        let expected = TrackStarted {
            track_id: Some(7),
            kind: Kind::Jingle,
            title: "T".into(),
            path: "/a.mp3".into(),
            ..TrackStarted::default()
        };
        assert_eq!(parse_event(line), Some(Report::Event(EngineEvent::Track(expected))));
        assert_eq!(parse_event("{\"event\":"), None);
    }

    struct Silent;

    #[async_trait]
    impl Program for Silent {
        async fn next(&self, _after: Option<u64>, _cut: bool) -> Option<crate::Item> {
            None
        }

        async fn authorize_live(&self, _user: &str, _password: &str) -> bool {
            false
        }
    }

    #[tokio::test]
    async fn scripts_are_compiled_one_at_a_time() {
        let folder = std::env::temp_dir().join(format!("fadrcast-compile-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        // Says so if it finds another one at work.
        let liquidsoap = "cd \"$0\"; mkdir turn || echo >> overlap; sleep 0.2; rmdir turn; echo >> compiled";
        let engine = || {
            let mut config = LiquidsoapConfig::for_tests();
            config.command = vec!["sh".into(), "-c".into(), liquidsoap.into(), folder.display().to_string()];
            LiquidsoapEngine::new(config, Arc::new(Silent))
        };
        let (first, second, third) = (engine(), engine(), engine());
        tokio::join!(first.shared.compile(), second.shared.compile(), third.shared.compile());
        assert_eq!(std::fs::read_to_string(folder.join("compiled")).unwrap().lines().count(), 3);
        assert!(!folder.join("overlap").exists());
        std::fs::remove_dir_all(folder).unwrap();
    }
}
