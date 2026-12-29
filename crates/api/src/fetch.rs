// SPDX-License-Identifier: AGPL-3.0-only
//! Reads what other sites publish: feeds, images and audio files, at addresses that people type.

use reqwest::dns::{Addrs, Name, Resolve, Resolving};
use reqwest::header::{self, HeaderMap};
use reqwest::{Client, Response, StatusCode, Url, redirect};
use std::error::Error;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;
use tokio::io::AsyncWriteExt;

/// The same as what people may send.
pub const LARGEST_FILE: u64 = 500 << 20;
const LARGEST_DOCUMENT: u64 = 20 << 20;
/// What stays free on the disk, in bytes: the database and the rest of the server need it.
const SPARE: u64 = 1 << 30;
/// Longest wait for an answer, and between two parts of it.
const PATIENCE: Duration = Duration::from_secs(30);

const INSIDE: &str = "This address leads inside the network of the server.";
const TOO_LARGE: &str = "This file is too large.";
pub const NO_ROOM: &str = "There is not enough room left on the server.";

/// Why something could not be read, for people.
pub type Result<T> = std::result::Result<T, String>;

/// What tells one version of a document from the next one.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Version {
    pub etag: Option<String>,
    pub last_modified: Option<String>,
}

pub enum Answer<T> {
    /// It is still the version we know.
    Same,
    New(T, Version),
}

pub struct Downloaded {
    /// Deleted with this, unless it was moved.
    pub file: Part,
    /// The one of an audio file.
    pub extension: &'static str,
}

/// A file being received, under a name that a scan does not look at.
pub struct Part(pub PathBuf);

impl Drop for Part {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

pub struct Fetcher {
    client: Client,
    /// Whether addresses inside the network are allowed.
    inside: bool,
}

impl Fetcher {
    pub fn new(inside: bool) -> reqwest::Result<Self> {
        let redirects = redirect::Policy::custom(move |attempt| {
            if attempt.previous().len() > 10 {
                return attempt.error("too many redirects");
            }
            match check(attempt.url(), inside) {
                Ok(()) => attempt.follow(),
                Err(reason) => attempt.error(reason),
            }
        });
        let client = Client::builder()
            .user_agent(concat!("Fadrcast/", env!("CARGO_PKG_VERSION")))
            .no_proxy()
            .connect_timeout(Duration::from_secs(10))
            .read_timeout(PATIENCE)
            .redirect(redirects)
            .dns_resolver(Arc::new(Resolver { inside }))
            .build()?;
        Ok(Self { client, inside })
    }

    /// The address someone typed, if it may be read.
    pub fn address(&self, text: &str) -> Result<String> {
        let url = Url::parse(text.trim()).map_err(|_| "Expected an address that starts with https://.".to_owned())?;
        check(&url, self.inside)?;
        Ok(url.into())
    }

    async fn ask(&self, url: &str, known: &Version) -> Result<Option<Response>> {
        let mut request = self.client.get(self.address(url)?);
        if let Some(etag) = &known.etag {
            request = request.header(header::IF_NONE_MATCH, etag);
        }
        if let Some(date) = &known.last_modified {
            request = request.header(header::IF_MODIFIED_SINCE, date);
        }
        let response = tokio::time::timeout(PATIENCE, request.send())
            .await
            .map_err(|_| "This site does not answer.".to_owned())?
            .map_err(|error| explain(&error))?;
        match response.status() {
            StatusCode::NOT_MODIFIED => Ok(None),
            status if status.is_success() => Ok(Some(response)),
            status => Err(format!("This site answers with the error {}.", status.as_u16())),
        }
    }

    /// Something small enough to hold in memory: a feed or an image.
    pub async fn document(&self, url: &str, known: &Version) -> Result<Answer<Vec<u8>>> {
        let Some(mut response) = self.ask(url, known).await? else { return Ok(Answer::Same) };
        let version = version(response.headers());
        let mut content = Vec::new();
        while let Some(chunk) = response.chunk().await.map_err(|error| explain(&error))? {
            content.extend(chunk);
            if content.len() as u64 > LARGEST_DOCUMENT {
                return Err(TOO_LARGE.into());
            }
        }
        Ok(Answer::New(content, version))
    }

    /// Whether there is an audio file there. Its content is not read.
    pub async fn probe(&self, url: &str) -> Result<()> {
        let response = self.ask(url, &Version::default()).await?;
        response.map_or(Ok(()), |response| extension(&response).map(|_| ()))
    }

    /// Write an audio file there, on the disk where it is going to stay.
    pub async fn file(&self, url: &str, known: &Version, to: &Path) -> Result<Answer<Downloaded>> {
        let Some(mut response) = self.ask(url, known).await? else { return Ok(Answer::Same) };
        let version = version(response.headers());
        let extension = extension(&response)?;
        let length = response.content_length().unwrap_or(0);
        if length > LARGEST_FILE {
            return Err(TOO_LARGE.into());
        }
        let failed = |error: std::io::Error| match error.kind() {
            std::io::ErrorKind::StorageFull => NO_ROOM.to_owned(),
            _ => {
                tracing::error!(%error, file = %to.display(), "cannot write a file");
                "The server cannot write in its music folder.".to_owned()
            }
        };
        if let Some(folder) = to.parent() {
            tokio::fs::create_dir_all(folder).await.map_err(failed)?;
            let disk = rustix::fs::statvfs(folder).map_err(|error| failed(error.into()))?;
            if disk.f_bavail.saturating_mul(disk.f_frsize) < SPARE + length {
                return Err(NO_ROOM.into());
            }
        }
        let file = Part(to.to_owned());
        let mut output = tokio::fs::File::create(to).await.map_err(failed)?;
        // The engine may run as someone else.
        output.set_permissions(std::fs::Permissions::from_mode(0o644)).await.map_err(failed)?;
        let mut size = 0;
        while let Some(chunk) = response.chunk().await.map_err(|error| explain(&error))? {
            size += chunk.len() as u64;
            if size > LARGEST_FILE {
                return Err(TOO_LARGE.into());
            }
            output.write_all(&chunk).await.map_err(failed)?;
        }
        output.sync_all().await.map_err(failed)?;
        Ok(Answer::New(Downloaded { file, extension }, version))
    }
}

fn version(headers: &HeaderMap) -> Version {
    let text = |name| headers.get(name).and_then(|value| value.to_str().ok()).map(str::to_owned);
    Version { etag: text(header::ETAG), last_modified: text(header::LAST_MODIFIED) }
}

/// What the site says it sends, or else what the address says.
fn extension(response: &Response) -> Result<&'static str> {
    let kind = response.headers().get(header::CONTENT_TYPE).and_then(|kind| kind.to_str().ok()).unwrap_or_default();
    let kind = kind.split(';').next().unwrap_or_default().trim().to_ascii_lowercase();
    let path = response.url().path().to_ascii_lowercase();
    let named = ["mp3", "flac", "ogg", "opus", "m4a", "aac", "wav", "aiff"]
        .into_iter()
        .find(|extension| path.strip_suffix(extension).is_some_and(|rest| rest.ends_with('.')));
    match kind.as_str() {
        "audio/mpeg" | "audio/mp3" | "audio/mpeg3" | "audio/x-mpeg" => Ok("mp3"),
        "audio/mp4" | "audio/x-m4a" | "audio/m4a" => Ok("m4a"),
        "audio/aac" | "audio/aacp" | "audio/x-aac" => Ok("aac"),
        "audio/ogg" | "application/ogg" => Ok(if named == Some("opus") { "opus" } else { "ogg" }),
        "audio/opus" => Ok("opus"),
        "audio/flac" | "audio/x-flac" => Ok("flac"),
        "audio/wav" | "audio/x-wav" | "audio/wave" | "audio/vnd.wave" => Ok("wav"),
        kind if kind.starts_with("text/") || kind.starts_with("image/") || kind.starts_with("video/") => {
            Err("There is no audio file at this address.".into())
        }
        _ => named.ok_or_else(|| "There is no audio file at this address.".into()),
    }
}

fn explain(error: &reqwest::Error) -> String {
    let mut cause: Option<&dyn Error> = Some(error);
    while let Some(error) = cause {
        if error.to_string().contains(INSIDE) {
            return INSIDE.into();
        }
        cause = error.source();
    }
    tracing::debug!(?error, "a site cannot be read");
    if error.is_timeout() || error.is_body() || error.is_decode() {
        "This site stopped answering.".into()
    } else if error.is_redirect() {
        "This address leads from one page to another without end.".into()
    } else {
        "This site cannot be reached.".into()
    }
}

/// Anyone with an account may type an address: it must not open what only this server can see.
fn check(url: &Url, inside: bool) -> Result<()> {
    if !["http", "https"].contains(&url.scheme()) {
        return Err("Expected an address that starts with https://.".into());
    }
    let host = url.host_str().unwrap_or_default().trim_matches(['[', ']']);
    match host.parse::<IpAddr>() {
        Ok(address) if !inside && !is_outside(address) => Err(INSIDE.into()),
        _ => Ok(()),
    }
}

/// Names are checked when they are looked up: the address that is checked is the one that is used.
struct Resolver {
    inside: bool,
}

impl Resolve for Resolver {
    fn resolve(&self, name: Name) -> Resolving {
        let inside = self.inside;
        Box::pin(async move {
            let mut found: Vec<SocketAddr> = tokio::net::lookup_host((name.as_str(), 0)).await?.collect();
            found.retain(|address| inside || is_outside(address.ip()));
            if found.is_empty() {
                return Err(INSIDE.into());
            }
            Ok(Box::new(found.into_iter()) as Addrs)
        })
    }
}

fn is_outside(address: IpAddr) -> bool {
    match address {
        IpAddr::V4(address) => is_outside_v4(address),
        IpAddr::V6(address) => is_outside_v6(address),
    }
}

fn is_outside_v4(address: Ipv4Addr) -> bool {
    let [a, b, c, _] = address.octets();
    !(address.is_private()
        || address.is_loopback()
        || address.is_link_local()
        || address.is_documentation()
        || a == 0
        || a >= 224
        || (a == 100 && (64..128).contains(&b))
        || (a == 192 && b == 0 && c == 0)
        || (a == 198 && (b == 18 || b == 19)))
}

fn is_outside_v6(address: Ipv6Addr) -> bool {
    if let Some(address) = address.to_ipv4_mapped() {
        return is_outside_v4(address);
    }
    let [a, b, ..] = address.segments();
    // Only what is routed on the Internet, without the ways to write an IPv4 address in it, nor the examples.
    (0x2000..0x4000).contains(&a) && a != 0x2002 && !(a == 0x2001 && (b == 0 || b == 0xdb8))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_internet_is_outside() {
        for outside in ["1.1.1.1", "91.121.0.1", "100.128.0.1", "2606:4700::1111", "::ffff:1.1.1.1"] {
            assert!(is_outside(outside.parse().unwrap()), "{outside}");
        }
        for inside in [
            "127.0.0.1",
            "0.0.0.0",
            "10.1.2.3",
            "172.17.0.1",
            "192.168.1.1",
            "169.254.169.254",
            "100.64.0.1",
            "255.255.255.255",
            "::1",
            "::",
            "fe80::1",
            "fd00::1",
            "::ffff:127.0.0.1",
            "64:ff9b::7f00:1",
            "2002:7f00:1::",
        ] {
            assert!(!is_outside(inside.parse().unwrap()), "{inside}");
        }
    }

    #[tokio::test]
    async fn addresses_inside_the_network_are_refused() {
        let fetcher = Fetcher::new(false).unwrap();
        for wrong in ["", "example.com/a.mp3", "file:///etc/passwd", "ftp://example.com/a.mp3"] {
            assert!(fetcher.address(wrong).unwrap_err().contains("https://"), "{wrong}");
        }
        for inside in ["http://127.0.0.1:8080/", "http://[::1]/a.mp3", "http://2130706433/", "http://0x7f.1/"] {
            assert_eq!(fetcher.address(inside).unwrap_err(), INSIDE, "{inside}");
        }
        assert_eq!(fetcher.probe("http://localhost:1/a.mp3").await.unwrap_err(), INSIDE);
        assert!(Fetcher::new(true).unwrap().address(" http://127.0.0.1/feed ").is_ok());
    }
}
