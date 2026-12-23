// SPDX-License-Identifier: AGPL-3.0-only
//! Private HTTP server that the Liquidsoap script calls: only on the loopback interface, and only
//! for who knows the token drawn at each start.

use crate::program::Program;
use fadrcast_core::{Error, Result};
use serde::Deserialize;
use std::io::Read;
use std::net::Ipv4Addr;
use std::sync::Arc;
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{Mutex, mpsc};
use tokio::task::JoinHandle;

/// The script waits a little longer than this for a command.
const COMMAND_WAIT: Duration = Duration::from_secs(25);
const MAX_REQUEST: usize = 16 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Command {
    /// Go to the next track.
    Skip,
    /// Go to the next track at this Unix time.
    Cut(i64),
    /// Ask again for the track prepared in advance.
    Refresh,
}

pub(crate) struct Control {
    /// Address and token, for the script.
    pub url: String,
    task: JoinHandle<()>,
}

impl Drop for Control {
    fn drop(&mut self) {
        self.task.abort();
    }
}

struct Handler {
    token: String,
    program: Arc<dyn Program>,
    commands: Arc<Mutex<mpsc::Receiver<Command>>>,
}

impl Control {
    pub async fn listen(program: Arc<dyn Program>, commands: Arc<Mutex<mpsc::Receiver<Command>>>) -> Result<Self> {
        let failed = |e: std::io::Error| Error::Engine(format!("cannot open the control port of the engine: {e}"));
        let mut random = [0u8; 24];
        std::fs::File::open("/dev/urandom").and_then(|mut source| source.read_exact(&mut random)).map_err(failed)?;
        let token: String = random.iter().map(|byte| format!("{byte:02x}")).collect();
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.map_err(failed)?;
        let url = format!("http://{}/{token}", listener.local_addr().map_err(failed)?);
        let handler = Arc::new(Handler { token, program, commands });
        let task = tokio::spawn(async move {
            loop {
                match listener.accept().await {
                    Ok((stream, _)) => {
                        let handler = handler.clone();
                        tokio::spawn(async move {
                            if let Err(error) = handler.answer(stream).await {
                                tracing::debug!(%error, "control request cut short");
                            }
                        });
                    }
                    Err(error) => {
                        tracing::warn!(%error, "control port of the engine");
                        tokio::time::sleep(Duration::from_millis(200)).await;
                    }
                }
            }
        });
        Ok(Self { url, task })
    }
}

impl Handler {
    async fn answer(&self, mut stream: TcpStream) -> std::io::Result<()> {
        let request = tokio::time::timeout(Duration::from_secs(5), read_request(&mut stream)).await??;
        let (status, body) = match request {
            Some((path, body)) => self.route(&path, &body).await,
            None => (400, String::new()),
        };
        let head = format!(
            "HTTP/1.1 {status} -\r\nContent-Type: text/plain; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            body.len()
        );
        stream.write_all(head.as_bytes()).await?;
        stream.write_all(body.as_bytes()).await?;
        stream.shutdown().await
    }

    async fn route(&self, path: &str, body: &[u8]) -> (u16, String) {
        let Some((token, action)) = path.trim_start_matches('/').split_once('/') else { return (404, String::new()) };
        if token != self.token {
            return (404, String::new());
        }
        if let Some((what @ ("next" | "cut"), after)) = action.split_once('/') {
            // How long it may play over the end of the one on air, when the script knows better.
            let (after, most) = after.split_once('/').unwrap_or((after, ""));
            let mut item = self.program.next(after.parse().ok(), what == "cut").await;
            if let (Some(item), Ok(most)) = (&mut item, most.parse()) {
                item.mix.seconds = item.mix.seconds.min(most);
            }
            return (200, item.map(|item| item.to_request()).unwrap_or_default());
        }
        if let Some(("unreadable", number)) = action.split_once('/') {
            if let Ok(number) = number.parse() {
                self.program.unreadable(number).await;
            }
            return (200, String::new());
        }
        match action {
            "commands" => {
                let mut commands = self.commands.lock().await;
                let command = match tokio::time::timeout(COMMAND_WAIT, commands.recv()).await {
                    Ok(Some(Command::Skip)) => "skip".to_owned(),
                    Ok(Some(Command::Cut(at))) => format!("cut {at}"),
                    Ok(Some(Command::Refresh)) => "refresh".to_owned(),
                    _ => String::new(),
                };
                (200, command)
            }
            "live" => {
                #[derive(Deserialize)]
                struct Credentials {
                    user: String,
                    password: String,
                }
                match serde_json::from_slice::<Credentials>(body) {
                    Ok(who) if self.program.authorize_live(&who.user, &who.password).await => (200, "yes".into()),
                    _ => (200, "no".into()),
                }
            }
            _ => (404, String::new()),
        }
    }
}

/// Path and body of a request, or `None` when it makes no sense.
async fn read_request(stream: &mut TcpStream) -> std::io::Result<Option<(String, Vec<u8>)>> {
    let mut data = Vec::new();
    let mut chunk = [0; 2048];
    loop {
        let read = stream.read(&mut chunk).await?;
        data.extend_from_slice(&chunk[..read]);
        if let Some(end) = data.windows(4).position(|window| window == b"\r\n\r\n") {
            let head = String::from_utf8_lossy(&data[..end]).into_owned();
            let length = head
                .lines()
                .filter_map(|line| line.split_once(':'))
                .find(|(name, _)| name.eq_ignore_ascii_case("content-length"))
                .and_then(|(_, value)| value.trim().parse::<usize>().ok())
                .unwrap_or(0);
            if data.len() >= end + 4 + length {
                let path = head.split_whitespace().nth(1).unwrap_or_default().to_owned();
                return Ok(Some((path, data[end + 4..end + 4 + length].to_vec())));
            }
        }
        if read == 0 || data.len() > MAX_REQUEST {
            return Ok(None);
        }
    }
}
