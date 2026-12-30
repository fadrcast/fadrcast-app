// SPDX-License-Identifier: AGPL-3.0-only
//! Keeps listeners connected while the stream of their station is down, for instance during an update of Fadrcast.
//! It runs as a program of its own: it must outlive the others.
//!
//! Each station on air has a hidden mount point, always fed. Icecast sends the listeners there when the stream stops.
//! They are brought back from here when it returns.
//!
//! Icecast could learn about a new station by reading its configuration again (`/admin/reloadconfig`). Never do that:
//! version 2.5.0 often stops answering for good when a source leaves afterwards.

use crate::files::write_atomic;
use crate::icecast::{IcecastClient, IcecastConfig, MountState};
use base64::Engine as _;
use base64::prelude::BASE64_STANDARD;
use fadrcast_core::{Error, Result};
use std::collections::HashMap;
use std::fs::{File, TryLockError};
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::{Duration, Instant, SystemTime};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::process::Command;
use tokio::task::JoinHandle;

const PREFIX: &str = "/standby";
/// How often the folder is read.
const LOOK_EVERY: Duration = Duration::from_millis(500);
/// Asked to stop, for instance because it is updated right after Fadrcast, it first waits for the stations to come back.
const LEAVE_WITHIN: Duration = Duration::from_secs(50);
const ENCODE_WITHIN: Duration = Duration::from_secs(90);

/// Where the listeners of this mount point wait.
pub fn mount_of(mount: &str) -> String {
    format!("{PREFIX}{mount}")
}

/// The mount point of the station, given that one or the one where its listeners wait.
pub fn station_mount(mount: &str) -> &str {
    mount.strip_prefix(PREFIX).filter(|station| station.starts_with('/')).unwrap_or(mount)
}

/// What each station gives this program: files, which are still there when Fadrcast is not.
#[derive(Debug, Clone)]
pub struct Shelter {
    pub folder: PathBuf,
}

impl Shelter {
    /// The sound of a station, in the format of [`encode`]. Without this file, its listeners hear nothing.
    pub fn sound(&self, station_id: i64) -> PathBuf {
        self.folder.join(format!("{station_id}.mp3"))
    }

    fn flag(&self, station_id: i64) -> PathBuf {
        self.folder.join(format!("{station_id}.mount"))
    }

    /// The station is meant to be on air: from now on, its listeners are kept when it is not.
    pub fn open(&self, station_id: i64, mount: &str) -> Result<()> {
        write_atomic(&self.flag(station_id), mount, 0o644)
    }

    /// The station left the air on purpose: its listeners leave with it.
    pub fn close(&self, station_id: i64) -> Result<()> {
        remove(&self.flag(station_id))
    }

    pub fn set_sound(&self, station_id: i64, frames: &[u8]) -> Result<()> {
        write_atomic(&self.sound(station_id), frames, 0o644)
    }

    pub fn clear_sound(&self, station_id: i64) -> Result<()> {
        remove(&self.sound(station_id))
    }

    /// Say that Fadrcast runs, for as long as the answer is kept: however it stops, the system takes the lock back.
    pub fn watched(&self) -> std::io::Result<File> {
        std::fs::create_dir_all(&self.folder)?;
        let lock = File::create(self.lock())?;
        lock.try_lock()?;
        Ok(lock)
    }

    fn is_watched(&self) -> bool {
        File::open(self.lock()).is_ok_and(|lock| matches!(lock.try_lock_shared(), Err(TryLockError::WouldBlock)))
    }

    fn lock(&self) -> PathBuf {
        self.folder.join("server.lock")
    }

    /// Stations to stand by for.
    fn posts(&self) -> std::io::Result<Vec<Post>> {
        let mut posts = Vec::new();
        for entry in std::fs::read_dir(&self.folder)? {
            let flag = entry?.path();
            if flag.extension().is_none_or(|extension| extension != "mount") {
                continue;
            }
            let mount = match std::fs::read_to_string(&flag) {
                Err(error) if error.kind() == ErrorKind::NotFound => continue,
                mount => mount?,
            };
            let sound = flag.with_extension("mp3");
            let sound = sound.metadata().and_then(|data| Ok((sound, data.modified()?))).ok();
            posts.push(Post { mount, sound });
        }
        Ok(posts)
    }
}

fn remove(file: &Path) -> Result<()> {
    match std::fs::remove_file(file) {
        Err(error) if error.kind() != ErrorKind::NotFound => {
            Err(Error::Storage(format!("cannot remove {}: {error}", file.display())))
        }
        _ => Ok(()),
    }
}

/// Changes as soon as anything about it does.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct Post {
    mount: String,
    sound: Option<(PathBuf, SystemTime)>,
}

struct Task(JoinHandle<()>);

impl Drop for Task {
    fn drop(&mut self) {
        self.0.abort();
    }
}

/// Stand by for every station on air, until `stopping` and until nobody needs it any more.
pub async fn stand_by(icecast: IcecastConfig, shelter: Shelter, stopping: impl Future<Output = ()>) {
    let client = IcecastClient::new(&icecast);
    let mut posts: HashMap<Post, Task> = HashMap::new();
    tokio::pin!(stopping);
    loop {
        // An unreadable folder is no reason to let listeners go.
        if let Ok(wanted) = shelter.posts() {
            posts.retain(|post, _| wanted.contains(post));
            for post in wanted {
                posts.entry(post.clone()).or_insert_with(|| {
                    tracing::info!(mount = post.mount, sound = post.sound.is_some(), "standing by");
                    let (icecast, client) = (icecast.clone(), client.clone());
                    Task(tokio::spawn(async move {
                        tokio::join!(feed(&icecast, &post), bring_back(&client, &post.mount));
                    }))
                });
            }
        }
        tokio::select! {
            () = &mut stopping => break,
            () = tokio::time::sleep(LOOK_EVERY) => {}
        }
    }
    let asked = Instant::now();
    // Without Fadrcast, no station comes back. Docker Compose does not even start it before this program has left, when
    // it updates both at once.
    while asked.elapsed() < LEAVE_WITHIN && shelter.is_watched() && someone_waits(&client, posts.keys()).await {
        tokio::time::sleep(LOOK_EVERY).await;
    }
}

/// Whether a station is down, or its listeners not back yet.
async fn someone_waits(client: &IcecastClient, posts: impl Iterator<Item = &Post>) -> bool {
    for Post { mount, .. } in posts {
        let Ok(state) = client.mount(mount).await else { return false };
        let waiting = client.listeners(&mount_of(mount)).await.unwrap_or_default();
        if state == MountState::Missing || !waiting.is_empty() {
            return true;
        }
    }
    false
}

/// Tell Icecast where to send the listeners when the stream stops, and call them back when it is there again.
async fn bring_back(client: &IcecastClient, mount: &str) {
    let mut seconds_live = 0u32;
    loop {
        if matches!(client.mount(mount).await, Ok(MountState::Live)) {
            // Icecast says yes to the first call without moving anyone, when the mount is not in its configuration.
            if (seconds_live < 5 || seconds_live.is_multiple_of(10))
                && let Err(error) = client.shelter(mount, &mount_of(mount)).await
            {
                tracing::debug!(mount, %error, "listeners not called back");
            }
            seconds_live = seconds_live.saturating_add(1);
        } else {
            seconds_live = 0;
        }
        tokio::time::sleep(Duration::from_secs(1)).await;
    }
}

/// Play the sound over and over. Never returns.
async fn feed(icecast: &IcecastConfig, post: &Post) {
    let sound = post.sound.as_ref().and_then(|(file, _)| std::fs::read(file).ok()).unwrap_or_default();
    let mut frames: Vec<&[u8]> = frames(&sound).collect();
    let silence = silent_frame();
    if frames.is_empty() {
        frames.push(&silence);
    }
    let mut told = false;
    loop {
        if let Err(error) = play(icecast, &mount_of(&post.mount), &frames).await
            && !std::mem::replace(&mut told, true)
        {
            tracing::warn!(mount = post.mount, %error, "standby stream cut, trying again");
        }
        tokio::time::sleep(Duration::from_secs(1)).await;
    }
}

/// Send the frames at the speed they are heard, until Icecast leaves.
async fn play(icecast: &IcecastConfig, mount: &str, frames: &[&[u8]]) -> std::io::Result<()> {
    let mut stream = TcpStream::connect((icecast.host.as_str(), icecast.port)).await?;
    let request = format!(
        "PUT {mount} HTTP/1.1\r\nHost: {}\r\nAuthorization: Basic {}\r\nUser-Agent: Fadrcast\r\n\
         Content-Type: audio/mpeg\r\nIce-Public: 0\r\nExpect: 100-continue\r\n\r\n",
        icecast.host,
        BASE64_STANDARD.encode(format!("source:{}", icecast.source_password)),
    );
    stream.write_all(request.as_bytes()).await?;
    let mut answer = [0; 512];
    let read = tokio::time::timeout(Duration::from_secs(10), stream.read(&mut answer)).await??;
    let answer = String::from_utf8_lossy(&answer[..read]);
    if !matches!(answer.split_whitespace().nth(1), Some("100" | "200")) {
        let status = answer.lines().next().unwrap_or_default();
        return Err(std::io::Error::other(format!("Icecast answered `{status}`")));
    }
    let mut frames = frames.iter().cycle();
    let (mut start, mut sent) = (Instant::now(), 0u64);
    loop {
        let due = (start.elapsed().as_secs_f64() * RATE / SAMPLES) as u64 + 1;
        // The machine was asleep: what was not heard then is lost.
        if due > sent + 400 {
            (start, sent) = (Instant::now(), 0);
            continue;
        }
        let sound: Vec<u8> = frames.by_ref().take((due - sent) as usize).copied().flatten().copied().collect();
        stream.write_all(&sound).await?;
        sent = due;
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

/// Of a frame, and of a second.
const SAMPLES: f64 = 1152.;
const RATE: f64 = 44_100.;

/// The frames of an MP3 in the format of the stations: Icecast mixes both streams in the ears of the same players.
/// Anything else is left out.
fn frames(mp3: &[u8]) -> impl Iterator<Item = &[u8]> {
    let mut rest = mp3;
    std::iter::from_fn(move || {
        while rest.len() >= 4 {
            // MPEG-1 layer III, 128 kb/s, 44.1 kHz, not mono. The third byte also says whether there is a byte more.
            let right = rest[0] == 0xFF && rest[1] & 0xFE == 0xFA && rest[2] & 0xFC == 0x90 && rest[3] >> 6 != 3;
            let length = 417 + usize::from(rest[2] >> 1 & 1);
            if right && rest.len() >= length {
                let (frame, after) = rest.split_at(length);
                rest = after;
                return Some(frame);
            }
            rest = &rest[1..];
        }
        None
    })
}

fn silent_frame() -> [u8; 417] {
    let mut frame = [0; 417];
    frame[..4].copy_from_slice(&[0xFF, 0xFB, 0x90, 0x00]);
    frame
}

/// Make the sound of a station out of a WAV file, exactly as Liquidsoap makes its stream. `folder` is for its work.
pub async fn encode(command: &[String], folder: &Path, media: &Path, wav: &[u8]) -> Result<Vec<u8>> {
    let failed = |reason: String| Error::Engine(format!("cannot convert the sound: {reason}"));
    let (source, script) = (folder.join("sound.wav"), folder.join("encode.liq"));
    write_atomic(&source, wav, 0o644)?;
    let path = crate::script::quoted(&source.to_string_lossy());
    // On its standard output: it may run in a container that writes nothing here.
    let content = format!(
        "settings.log.stdout := false\nsettings.log.file := false\ns = once(single({path}))\n\
         clock.assign_new(sync=\"none\", [s])\n\
         o = output.file(%mp3(bitrate=128), fallible=true, \"/dev/stdout\", s)\no.on_stop(synchronous=true, shutdown)\n"
    );
    write_atomic(&script, content, 0o644)?;
    let (program, arguments) =
        command.split_first().ok_or_else(|| Error::Config("the Liquidsoap command is empty".into()))?;
    let output = Command::new(program)
        .args(arguments)
        .arg(&script)
        .env("FADRCAST_DATA_PATH", folder)
        .env("FADRCAST_MEDIA_PATH", media)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .kill_on_drop(true)
        .output();
    let output = tokio::time::timeout(ENCODE_WITHIN, output)
        .await
        .map_err(|_| failed("it takes too long".into()))?
        .map_err(|error| failed(error.to_string()))?;
    let sound = frames(&output.stdout).collect::<Vec<_>>().concat();
    if sound.is_empty() {
        return Err(failed("Liquidsoap returned no sound".into()));
    }
    Ok(sound)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shelter(name: &str) -> Shelter {
        let folder = std::env::temp_dir().join(format!("fadrcast-standby-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        Shelter { folder }
    }

    #[test]
    fn listeners_wait_next_to_their_station() {
        assert_eq!(mount_of("/stream/rock"), "/standby/stream/rock");
        for mount in ["/stream/rock", "/standby/stream/rock"] {
            assert_eq!(station_mount(mount), "/stream/rock");
        }
        assert_eq!(station_mount("/standby-fm"), "/standby-fm");
    }

    #[test]
    fn keeps_only_the_frames_players_expect() {
        let mut padded = vec![0; 418];
        padded[..4].copy_from_slice(&[0xFF, 0xFB, 0x92, 0x64]);
        let mut mono = silent_frame();
        mono[3] = 0xC0;
        let mp3 =
            [b"ID3 tag\xFF".as_slice(), &silent_frame(), &padded, &mono, &silent_frame(), &padded[..100]].concat();
        let lengths: Vec<_> = frames(&mp3).map(<[u8]>::len).collect();
        assert_eq!(lengths, [417, 418, 417]);
        assert_eq!(frames(b"not audio at all").count(), 0);
    }

    #[test]
    fn knows_whether_fadrcast_runs() {
        let shelter = shelter("lock");
        assert!(!shelter.is_watched());
        let server = shelter.watched().unwrap();
        assert!(shelter.is_watched());
        drop(server);
        assert!(!shelter.is_watched());
    }

    #[test]
    fn stands_by_for_stations_meant_to_be_on_air() {
        let shelter = shelter("posts");
        shelter.open(1, "/stream/rock").unwrap();
        shelter.open(2, "/stream/jazz").unwrap();
        shelter.set_sound(2, &silent_frame()).unwrap();
        shelter.close(1).unwrap();
        shelter.close(1).unwrap();
        let posts = shelter.posts().unwrap();
        assert_eq!(posts.len(), 1);
        assert_eq!(posts[0].mount, "/stream/jazz");
        assert_eq!(posts[0].sound.as_ref().unwrap().0, shelter.sound(2));
        shelter.clear_sound(2).unwrap();
        assert!(shelter.posts().unwrap()[0].sound.is_none());
    }
}
