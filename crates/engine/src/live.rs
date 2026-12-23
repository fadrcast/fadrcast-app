// SPDX-License-Identifier: AGPL-3.0-only
//! The port where people connect to take the air live. There is one for every station: the mount point they
//! type tells which one they want.

use fadrcast_core::{Error, Result};
use std::collections::HashMap;
use std::net::Ipv4Addr;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::Semaphore;

const MAX_HEAD: usize = 16 * 1024;
/// How long a client may take to say what it wants.
const HEAD_TIMEOUT: Duration = Duration::from_secs(10);
/// The port is open to the world.
const MAX_CONNECTIONS: usize = 200;

pub struct LiveDoor {
    bind: String,
    port: u16,
    /// Private port of the engine behind each mount point.
    engines: Mutex<HashMap<String, u16>>,
}

/// A mount point is served for as long as this lives.
pub(crate) struct OpenDoor {
    door: Arc<LiveDoor>,
    mount: String,
    /// Where the engine must listen, on the loopback interface.
    pub port: u16,
}

impl Drop for OpenDoor {
    fn drop(&mut self) {
        let mut engines = self.door.engines();
        // A newer engine may have replaced this one.
        if engines.get(&self.mount) == Some(&self.port) {
            engines.remove(&self.mount);
        }
    }
}

impl std::fmt::Debug for LiveDoor {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "LiveDoor({}:{})", self.bind, self.port)
    }
}

impl LiveDoor {
    pub fn new(bind: impl Into<String>, port: u16) -> Self {
        Self { bind: bind.into(), port, engines: Mutex::default() }
    }

    fn engines(&self) -> MutexGuard<'_, HashMap<String, u16>> {
        self.engines.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Find a free port for an engine, and send it whoever asks for this mount point.
    pub(crate) fn open_to(self: &Arc<Self>, mount: &str) -> Result<OpenDoor> {
        let failed = |e| Error::Engine(format!("no free port for the live: {e}"));
        let port = std::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
            .and_then(|listener| listener.local_addr())
            .map_err(failed)?
            .port();
        self.engines().insert(mount.to_owned(), port);
        Ok(OpenDoor { door: self.clone(), mount: mount.to_owned(), port })
    }

    /// Let people in, for as long as the port can be used.
    pub async fn serve(&self) -> Result<()> {
        let failed = |e| Error::Engine(format!("cannot open the live port {}:{}: {e}", self.bind, self.port));
        let listener = TcpListener::bind((self.bind.as_str(), self.port)).await.map_err(failed)?;
        let places = Arc::new(Semaphore::new(MAX_CONNECTIONS));
        loop {
            let (mut client, _) = match listener.accept().await {
                Ok(accepted) => accepted,
                Err(error) => {
                    tracing::warn!(%error, "live port");
                    tokio::time::sleep(Duration::from_millis(200)).await;
                    continue;
                }
            };
            let Ok(place) = places.clone().try_acquire_owned() else { continue };
            // Read here, while the table is at hand; the rest goes on by itself.
            let engines = self.engines().clone();
            tokio::spawn(async move {
                let _place = place;
                let head = match tokio::time::timeout(HEAD_TIMEOUT, read_head(&mut client)).await {
                    Ok(Ok(Some(head))) => head,
                    _ => return,
                };
                let engine = requested_mount(&head).and_then(|mount| engines.get(&mount).copied());
                let Some(port) = engine else {
                    let _ = client.write_all(b"HTTP/1.0 404 Not Found\r\nContent-Length: 0\r\n\r\n").await;
                    return;
                };
                if let Err(error) = relay(client, port, &head).await {
                    tracing::debug!(%error, "live connection cut short");
                }
            });
        }
    }
}

async fn relay(mut client: TcpStream, port: u16, head: &[u8]) -> std::io::Result<()> {
    let mut engine = TcpStream::connect((Ipv4Addr::LOCALHOST, port)).await?;
    engine.write_all(head).await?;
    tokio::io::copy_bidirectional(&mut client, &mut engine).await?;
    Ok(())
}

/// Everything received up to the end of the headers, and what came along with them.
async fn read_head(client: &mut TcpStream) -> std::io::Result<Option<Vec<u8>>> {
    let mut head = Vec::new();
    let mut chunk = [0; 2048];
    loop {
        let read = client.read(&mut chunk).await?;
        if read == 0 || head.len() > MAX_HEAD {
            return Ok(None);
        }
        head.extend_from_slice(&chunk[..read]);
        if head.windows(4).any(|end| end == b"\r\n\r\n") {
            return Ok(Some(head));
        }
    }
}

/// `SOURCE /dj ICE/1.0` and `PUT /dj HTTP/1.1` send sound, `GET /admin/metadata?mount=/dj` sends a title.
fn requested_mount(head: &[u8]) -> Option<String> {
    let line = head.split(|byte| *byte == b'\r').next()?;
    let target = std::str::from_utf8(line).ok()?.split_whitespace().nth(1)?;
    let (path, query) = target.split_once('?').unwrap_or((target, ""));
    let mount = match path {
        "/admin/metadata" | "/admin/metadata.xsl" => {
            query.split('&').find_map(|field| field.strip_prefix("mount=")).map(decoded)?
        }
        path => decoded(path),
    };
    Some(if mount.starts_with('/') { mount } else { format!("/{mount}") })
}

/// `%2Fdj` is `/dj`.
fn decoded(value: &str) -> String {
    let bytes = value.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        let code = (bytes[index] == b'%')
            .then(|| bytes.get(index + 1..index + 3).and_then(|code| std::str::from_utf8(code).ok()))
            .flatten()
            .and_then(|code| u8::from_str_radix(code, 16).ok());
        decoded.push(code.unwrap_or(bytes[index]));
        index += if code.is_some() { 3 } else { 1 };
    }
    String::from_utf8_lossy(&decoded).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_mount_tells_which_station_is_wanted() {
        for (line, mount) in [
            ("SOURCE /dj ICE/1.0", "/dj"),
            ("PUT /stream/rock HTTP/1.1", "/stream/rock"),
            ("GET /admin/metadata?mode=updinfo&mount=%2Fstream%2Frock&song=a HTTP/1.0", "/stream/rock"),
        ] {
            assert_eq!(requested_mount(format!("{line}\r\nHost: x\r\n\r\n").as_bytes()).as_deref(), Some(mount));
        }
        assert_eq!(requested_mount(b"GET /admin/metadata?mode=updinfo HTTP/1.0\r\n\r\n"), None);
        assert_eq!(decoded("100%"), "100%");
    }

    #[tokio::test]
    async fn everyone_goes_to_the_engine_of_their_station() {
        let probe = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = probe.local_addr().unwrap().port();
        drop(probe);
        let door = Arc::new(LiveDoor::new("127.0.0.1", port));
        let open = door.open_to("/rock").unwrap();
        let engine = TcpListener::bind(("127.0.0.1", open.port)).await.unwrap();
        tokio::spawn({
            let door = door.clone();
            async move { door.serve().await }
        });
        tokio::time::sleep(Duration::from_millis(100)).await;
        let ask = async |mount: &str| {
            let mut client = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
            client.write_all(format!("SOURCE {mount} ICE/1.0\r\n\r\nsound").as_bytes()).await.unwrap();
            client
        };
        let mut lost = ask("/jazz").await;
        let mut answer = String::new();
        lost.read_to_string(&mut answer).await.unwrap();
        assert!(answer.starts_with("HTTP/1.0 404"));

        let mut client = ask("/rock").await;
        let (mut heard, _) = engine.accept().await.unwrap();
        let mut request = [0; 27];
        heard.read_exact(&mut request).await.unwrap();
        assert_eq!(&request, b"SOURCE /rock ICE/1.0\r\n\r\nsou");
        heard.write_all(b"ok").await.unwrap();
        let mut answer = [0; 2];
        client.read_exact(&mut answer).await.unwrap();
        assert_eq!(&answer, b"ok");
        drop(open);
        assert!(door.engines().is_empty());
    }
}
