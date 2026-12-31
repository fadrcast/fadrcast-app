// SPDX-License-Identifier: AGPL-3.0-only
//! The door of the streams: Icecast asks here before it lets a listener in. Only someone who knows the token, made
//! from the admin password of Icecast, is answered.

use crate::http::{read_request, write_answer};
use async_trait::async_trait;
use fadrcast_core::{Error, Result};
use hmac::{Hmac, KeyInit, Mac};
use sha2::Sha256;
use std::net::IpAddr;
use std::sync::Arc;
use std::time::Duration;
use tokio::net::{TcpListener, TcpStream};
use tokio::task::JoinHandle;

#[async_trait]
pub trait Doorman: Send + Sync {
    /// The file to play instead of the stream at this mount point, as a path of the files of Icecast. Nothing: the
    /// listener may hear the stream.
    async fn instead(&self, mount: &str, ip: IpAddr) -> Option<String>;
}

/// It travels in clear in each question of Icecast: the password cannot be found from it.
pub fn token(admin_password: &str) -> String {
    let mut mac = Hmac::<Sha256>::new_from_slice(admin_password.as_bytes()).expect("HMAC takes a key of any length");
    mac.update(b"fadrcast listener check");
    mac.finalize().into_bytes().iter().map(|byte| format!("{byte:02x}")).collect()
}

pub struct Gate {
    task: JoinHandle<()>,
}

impl Drop for Gate {
    fn drop(&mut self) {
        self.task.abort();
    }
}

impl Gate {
    pub async fn open(bind: &str, port: u16, admin_password: &str, doorman: Arc<dyn Doorman>) -> Result<Self> {
        let listener = TcpListener::bind((bind, port))
            .await
            .map_err(|e| Error::Engine(format!("cannot check listeners on {bind}:{port}: {e}")))?;
        let path = format!("/{}", token(admin_password));
        let task = tokio::spawn(async move {
            loop {
                match listener.accept().await {
                    Ok((stream, _)) => {
                        let (path, doorman) = (path.clone(), doorman.clone());
                        tokio::spawn(async move {
                            if let Err(error) = answer(stream, &path, doorman.as_ref()).await {
                                tracing::debug!(%error, "listener check cut short");
                            }
                        });
                    }
                    Err(error) => {
                        tracing::warn!(%error, "listener check");
                        tokio::time::sleep(Duration::from_millis(200)).await;
                    }
                }
            }
        });
        Ok(Self { task })
    }
}

async fn answer(mut stream: TcpStream, expected: &str, doorman: &dyn Doorman) -> std::io::Result<()> {
    let request = tokio::time::timeout(Duration::from_secs(5), read_request(&mut stream)).await??;
    let Some((path, body)) = request else { return write_answer(&mut stream, 400, "", "").await };
    if path != expected {
        return write_answer(&mut stream, 404, "", "").await;
    }
    let mut headers = String::from("x-icecast-auth-result: ok\r\n");
    if let Some((mount, ip)) = listener(&body)
        && let Some(file) = doorman.instead(&mount, ip).await
    {
        headers.push_str("x-icecast-auth-alter-action: rewrite\r\n");
        headers.push_str(&format!("x-icecast-auth-alter-argument: {file}\r\n"));
    }
    write_answer(&mut stream, 200, &headers, "").await
}

/// The mount point and address in a form sent by Icecast.
fn listener(body: &[u8]) -> Option<(String, IpAddr)> {
    let form = reqwest::Url::parse(&format!("http://form/?{}", std::str::from_utf8(body).ok()?)).ok()?;
    let field = |wanted: &str| form.query_pairs().find(|(name, _)| name == wanted).map(|(_, value)| value);
    // As the listener typed it: Icecast serves `/r%6Fck?x` like `/rock`.
    let asked = field("mount")?;
    let mount = decoded(asked.split(['?', '#']).next()?);
    let ip: IpAddr = field("ip")?.parse().ok()?;
    Some((mount, ip.to_canonical()))
}

fn decoded(path: &str) -> String {
    let mut bytes = path.bytes();
    let mut decoded = Vec::with_capacity(path.len());
    while let Some(byte) = bytes.next() {
        let pair = (byte == b'%').then(|| {
            let mut rest = bytes.clone();
            let high = char::from(rest.next()?).to_digit(16)?;
            let low = char::from(rest.next()?).to_digit(16)?;
            Some((rest, (high * 16 + low) as u8))
        });
        match pair.flatten() {
            Some((rest, value)) => {
                bytes = rest;
                decoded.push(value);
            }
            None => decoded.push(byte),
        }
    }
    String::from_utf8_lossy(&decoded).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    struct NoRock;

    #[async_trait]
    impl Doorman for NoRock {
        async fn instead(&self, mount: &str, ip: IpAddr) -> Option<String> {
            (mount == "/stream/rock" && ip.to_string() == "203.0.113.9").then(|| "/geo/1.mp3".into())
        }
    }

    #[test]
    fn the_token_does_not_tell_the_password() {
        // Computed with another program. When it changes, nobody can listen until Icecast restarts.
        assert_eq!(token("secret"), "47b9db497a7992760d411b578db09e8aa40b4eeef85000e9828df41cf8da71b2");
        assert_ne!(token("secret"), token("secres"));
    }

    /// What Icecast 2.5 sends.
    #[test]
    fn reads_the_form_of_icecast() {
        let form = b"action=listener%5fadd&client=5&mount=%2fstream%2f%2572ock%3fip%3d2%2e2&ip=203%2e0%2e113%2e9&agent=x%26ip%3d1";
        assert_eq!(listener(form), Some(("/stream/rock".into(), "203.0.113.9".parse().unwrap())));
        assert_eq!(listener(b"mount=%2fa&ip=nowhere"), None);
        assert_eq!(decoded("/100%/%zz%4"), "/100%/%zz%4");
    }

    #[tokio::test]
    async fn answers_who_knows_the_token() {
        let gate = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = gate.local_addr().unwrap().port();
        drop(gate);
        let _gate = Gate::open("127.0.0.1", port, "secret", Arc::new(NoRock)).await.unwrap();
        let ask = async |path: &str, ip: &str| {
            let form = format!("mount=%2fstream%2frock&ip={ip}");
            let request = format!("POST {path} HTTP/1.1\r\nContent-Length: {}\r\n\r\n{form}", form.len());
            let mut stream = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
            stream.write_all(request.as_bytes()).await.unwrap();
            let mut answer = String::new();
            stream.read_to_string(&mut answer).await.unwrap();
            answer
        };
        let right = format!("/{}", token("secret"));

        let blocked = ask(&right, "203.0.113.9").await;
        assert!(blocked.contains("x-icecast-auth-result: ok\r\n"), "{blocked}");
        assert!(blocked.contains("x-icecast-auth-alter-argument: /geo/1.mp3\r\n"), "{blocked}");

        let allowed = ask(&right, "198.51.100.4").await;
        assert!(allowed.contains("x-icecast-auth-result: ok\r\n"), "{allowed}");
        assert!(!allowed.contains("x-icecast-auth-alter-action"), "{allowed}");

        let stranger = ask("/nope", "198.51.100.4").await;
        assert!(stranger.starts_with("HTTP/1.1 404") && !stranger.contains("x-icecast"), "{stranger}");
    }
}
