// SPDX-License-Identifier: AGPL-3.0-only
//! Builds isolated applications for tests, each with its own SQLite database.

pub use crate::models::{Role, Station, User};

use crate::accounts::{self, NewAccount};
use crate::config::Radio;
use crate::models::Member;
use laravel::Application;
use laravel::foundation::ApplicationBuilder;
use laravel::model::create;
use std::path::PathBuf;

/// The smallest image there is, as GIF.
pub const PIXEL: &[u8] =
    b"GIF89a\x01\0\x01\0\x80\x01\0\0\0\0\xff\xff\xff!\xf9\x04\x01\0\0\x01\0,\0\0\0\0\x01\0\x01\0\0\x02\x02L\x01\0;";

/// For an application built by hand: its assistants' tools have nothing to call.
pub fn configure() -> ApplicationBuilder {
    isolate(crate::configure(Default::default()))
}

fn isolate(builder: ApplicationBuilder) -> ApplicationBuilder {
    // Stations create folders.
    let folder = std::env::temp_dir().join(format!("fadrcast-tests-{}", std::process::id()));
    builder
        .for_testing(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."))
        .with_envs([
            ("APP_ENV", "testing"),
            ("APP_DEBUG", "false"),
            ("BCRYPT_ROUNDS", "4"),
            ("DB_CONNECTION", "sqlite"),
            ("DATABASE_URL", "sqlite::memory:"),
            ("CACHE_STORE", "memory"),
            ("QUEUE_CONNECTION", "sync"),
            ("SESSION_DRIVER", "memory"),
            ("STATION_NAME", "Test radio"),
            ("ICECAST_SOURCE_PASSWORD", "source"),
            ("ICECAST_ADMIN_PASSWORD", "admin"),
            ("DATA_PATH", &folder.join("data").to_string_lossy()),
            ("UPDATE_FEED", ""),
            ("UPDATER_PATH", "/nowhere"),
            // The sites of the tests are on this machine.
            ("FETCH_INSIDE", "true"),
            ("MEDIA_PATH", &folder.join("media").to_string_lossy()),
        ])
        .refresh_database()
}

/// With a server for e-mails, which `mail::fake` replaces.
pub fn create_with_mail() -> Application {
    built(|builder| builder.with_envs([("SMTP_HOST", "localhost"), ("APP_URL", "https://radio.test")]))
}

/// With folders of its own, where a test plays the part of the updater, and someone to tell.
pub fn create_with_updater() -> Application {
    let folder = std::env::temp_dir().join(format!("fadrcast-updates-{}", laravel::str::random(12)));
    std::fs::create_dir_all(&folder).unwrap_or_else(|error| panic!("{error}"));
    let folder = folder.to_string_lossy().into_owned();
    built(move |builder| {
        builder.with_envs([
            ("UPDATE_FEED", "https://updates.test/CHANGELOG.md"),
            ("UPDATER_PATH", &folder),
            ("DATA_PATH", &folder),
            ("ALERT_WEBHOOK_URL", "https://hooks.test/a-secret"),
            ("SMTP_HOST", "localhost"),
            ("APP_URL", "https://radio.test"),
        ])
    })
}

pub fn create() -> Application {
    built(|builder| builder)
}

fn built(adjust: impl FnOnce(ApplicationBuilder) -> ApplicationBuilder) -> Application {
    crate::build(|builder| adjust(isolate(builder))).unwrap_or_else(|error| panic!("{error}"))
}

/// The first station, which comes with the first account.
pub async fn station() -> laravel::Result<Station> {
    if let Some(station) = Station::query().first().await? {
        return Ok(station);
    }
    account("ada", true).await?;
    Station::query().first_or_fail().await
}

/// Where the files of the first station are.
pub async fn music_folder() -> laravel::Result<PathBuf> {
    let station = station().await?;
    Ok(laravel::config().section::<Radio>().media.join(station.folder))
}

/// Someone who owns the team of the first station and manages the server, for `acting_as`.
pub async fn admin() -> laravel::Result<User> {
    station().await?;
    User::query().filter(User::is_admin.eq(true)).first_or_fail().await
}

/// Someone else in that team.
pub async fn editor() -> laravel::Result<User> {
    member(Role::Editor).await
}

pub async fn member(role: Role) -> laravel::Result<User> {
    let team_id = station().await?.team_id;
    let user = account(&laravel::str::random(8).to_lowercase(), false).await?;
    create!(Member { team_id, user_id: user.id, role }).await?;
    Ok(user)
}

/// Someone who is in no other team than their own.
pub async fn stranger() -> laravel::Result<User> {
    station().await?;
    account(&laravel::str::random(8).to_lowercase(), false).await
}

async fn account(name: &str, is_admin: bool) -> laravel::Result<User> {
    let (name, email) = (name.to_owned(), format!("{name}@example.com"));
    accounts::create(NewAccount { name, email, password: "a long password".into(), is_admin }).await
}

pub fn setup_code() -> &'static str {
    crate::http::auth::setup_code()
}

/// A short silent WAV file, different for each `frames`: 8000 of them last a second.
#[cfg(test)]
pub fn sound(frames: u32) -> Vec<u8> {
    let mut wav = b"RIFF\0\0\0\0WAVEfmt \x10\0\0\0\x01\0\x01\0\x40\x1f\0\0\x80\x3e\0\0\x02\0\x10\0data".to_vec();
    wav.extend((frames * 2).to_le_bytes());
    wav.resize(44 + frames as usize * 2, 0);
    wav[4..8].copy_from_slice(&(36 + frames * 2).to_le_bytes());
    wav
}

#[cfg(test)]
type Pages = std::collections::HashMap<String, (String, Vec<u8>)>;

/// A site on this machine, whose pages change during a test.
#[cfg(test)]
#[derive(Clone, Default)]
pub struct Site {
    pub address: String,
    /// Path, type and content. The version of a page is a hash of its content.
    pages: std::sync::Arc<std::sync::Mutex<Pages>>,
    /// What was asked, with the status of the answer.
    pub asked: std::sync::Arc<std::sync::Mutex<Vec<String>>>,
    /// Milliseconds between a question and its answer.
    pub delay: std::sync::Arc<std::sync::atomic::AtomicU64>,
}

#[cfg(test)]
impl Site {
    pub async fn open() -> Self {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let site = Self { address: format!("http://{}", listener.local_addr().unwrap()), ..Self::default() };
        let pages = site.clone();
        tokio::spawn(async move {
            while let Ok((stream, _)) = listener.accept().await {
                tokio::spawn(pages.clone().answer(stream));
            }
        });
        site
    }

    pub fn put(&self, path: &str, kind: &str, content: impl Into<Vec<u8>>) {
        self.pages.lock().unwrap().insert(path.into(), (kind.into(), content.into()));
    }

    pub fn remove(&self, path: &str) {
        self.pages.lock().unwrap().remove(path);
    }

    /// What was asked since the last call.
    pub fn requests(&self) -> Vec<String> {
        std::mem::take(&mut *self.asked.lock().unwrap())
    }

    async fn answer(self, mut stream: tokio::net::TcpStream) {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let mut request = Vec::new();
        while !request.ends_with(b"\r\n\r\n") {
            let Ok(byte) = stream.read_u8().await else { return };
            request.push(byte);
        }
        let request = String::from_utf8_lossy(&request).into_owned();
        let path = request.split(' ').nth(1).unwrap_or_default().to_owned();
        let page = self.pages.lock().unwrap().get(&path).cloned();
        let (status, kind, content) = match page {
            Some((kind, content)) => {
                let is_known = request.contains(&fadrcast_library::fingerprint_of(&content));
                if is_known { (304, kind, Vec::new()) } else { (200, kind, content) }
            }
            None => (404, "text/plain".into(), b"no".to_vec()),
        };
        self.asked.lock().unwrap().push(format!("{path} {status}"));
        let delay = self.delay.load(std::sync::atomic::Ordering::Relaxed);
        tokio::time::sleep(std::time::Duration::from_millis(delay)).await;
        let etag = fadrcast_library::fingerprint_of(&content);
        let head = format!(
            "HTTP/1.1 {status} OK\r\ncontent-type: {kind}\r\ncontent-length: {}\r\netag: \"{etag}\"\r\n\
             connection: close\r\n\r\n",
            content.len()
        );
        let _ = stream.write_all(head.as_bytes()).await;
        let _ = stream.write_all(&content).await;
    }
}
