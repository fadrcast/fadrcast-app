// SPDX-License-Identifier: AGPL-3.0-only
//! Keeps the tracks of a station in line with its music folder.

use crate::audience::now;
use crate::covers;
use crate::models::{Category, Station, Track, merge};
use crate::radio::stopping;
use crate::waveforms;
use fadrcast_core::{Error, Result};
use fadrcast_engine::files::audio_files;
use fadrcast_library::{
    FoundFile, KnownFile, Loudness, Points, Tags, analyse, compare, fingerprint, read_cover, read_tags, title_from_path,
};
use laravel::db;
use laravel::model::{create, update};
use serde::Serialize;
use std::collections::{BTreeSet, HashMap, HashSet, VecDeque};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use tokio::sync::watch;
use tokio::task::JoinSet;

/// What a scan did so far.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "api.ts"))]
pub struct ScanStatus {
    pub running: bool,
    /// Files to read: new ones and those that changed.
    pub total: usize,
    pub done: usize,
    pub added: usize,
    pub updated: usize,
    pub moved: usize,
    pub missing: usize,
    /// Files that cannot be played.
    pub failed: usize,
    /// Why the scan stopped before the end.
    pub message: Option<String>,
    pub started_at: Option<i64>,
    pub finished_at: Option<i64>,
}

/// Clones share the same state.
#[derive(Clone)]
pub struct Library {
    station_id: i64,
    pub media: PathBuf,
    status: watch::Sender<ScanStatus>,
    again: Arc<AtomicBool>,
}

enum Job {
    New {
        file: FoundFile,
        may_have_moved: bool,
    },
    Changed(i64, FoundFile),
    /// Imported before Fadrcast looked for images and points.
    Complete(Incomplete),
}

struct Incomplete {
    id: i64,
    path: String,
    fingerprint: String,
    cover: bool,
    points: bool,
}

/// Where the scan keeps what it takes from files.
struct Folders {
    media: PathBuf,
    covers: PathBuf,
    waveforms: PathBuf,
}

enum Outcome {
    Moved { file: FoundFile, fingerprint: String },
    Read { job: Job, content: Content },
    Completed { job: Incomplete, cover: Option<String>, points: Points },
}

struct Content {
    fingerprint: String,
    tags: Tags,
    loudness: Option<Loudness>,
    points: Points,
    cover: Option<String>,
    error: Option<String>,
}

impl Library {
    pub fn new(station_id: i64, media: PathBuf) -> Self {
        Self { station_id, media, status: watch::Sender::default(), again: Arc::default() }
    }

    pub fn status(&self) -> ScanStatus {
        self.status.borrow().clone()
    }

    /// Scan in the background. During a scan, another one follows it, for the files it already went past.
    pub fn start(&self) -> laravel::Result<()> {
        if !self.begin() {
            self.again.store(true, Ordering::SeqCst);
            return Ok(());
        }
        let library = self.clone();
        laravel::task::background(async move {
            tokio::select! {
                () = library.run() => Ok(()),
                stopped = stopping() => stopped,
            }
        })
    }

    /// Scan and wait for the end.
    pub async fn scan(&self) -> laravel::Result<ScanStatus> {
        if !self.begin() {
            return Err(Error::Busy.into());
        }
        self.run().await;
        Ok(self.status())
    }

    /// Take into account the files that were just put in the folder: a scan that started after them is over.
    pub async fn settle(&self) {
        while !self.begin() {
            let _ = self.status.subscribe().wait_for(|status| !status.running).await;
        }
        self.run().await;
    }

    fn begin(&self) -> bool {
        self.status.send_if_modified(|status| {
            let free = !status.running;
            if free {
                *status = ScanStatus { running: true, started_at: Some(now()), ..ScanStatus::default() };
            }
            free
        })
    }

    async fn run(&self) {
        loop {
            self.again.store(false, Ordering::SeqCst);
            let result = self.synchronize().await;
            if let Err(error) = &result {
                tracing::error!(%error, "library scan interrupted");
            }
            if result.is_ok() && self.again.load(Ordering::SeqCst) {
                continue;
            }
            self.status.send_modify(|status| {
                status.running = false;
                status.finished_at = Some(now());
                status.message = result.err().map(|error| error.to_string());
            });
            return;
        }
    }

    async fn synchronize(&self) -> laravel::Result<()> {
        let station = Station::find_or_fail(self.station_id).await?;
        // An older station may still have the folder where those of the others are.
        let mut others = Vec::new();
        if station.folder.is_empty() {
            others = Station::query().filter(Station::folder.ne("")).get().await?;
        }
        let others: Vec<_> = others.into_iter().map(|station| self.media.join(station.folder)).collect();
        let media = self.media.clone();
        let found = tokio::task::spawn_blocking(move || find(&media, &others)).await??;
        let tracks = Track::query().filter(Track::station_id.eq(self.station_id)).get().await?;
        let known: Vec<_> = tracks
            .iter()
            .map(|track| KnownFile {
                id: track.id,
                path: track.path.clone(),
                size: track.size,
                modified: track.modified_at,
            })
            .collect();
        let changes = compare(&known, found);
        let mut gone: HashSet<_> = changes.gone.iter().copied().collect();
        let moved: HashMap<_, _> = tracks
            .iter()
            .filter(|track| gone.contains(&track.id) && !track.fingerprint.is_empty())
            .map(|track| (track.fingerprint.clone(), track.id))
            .collect();
        let missing: HashSet<_> = tracks.iter().filter(|track| track.missing).map(|track| track.id).collect();
        let back = changes.present.into_iter().filter(|id| missing.contains(id)).collect();
        set_missing(back, false).await?;

        let mut jobs: VecDeque<_> =
            changes.new.into_iter().map(|file| Job::New { file, may_have_moved: !moved.is_empty() }).collect();
        jobs.extend(changes.modified.into_iter().map(|(id, file)| Job::Changed(id, file)));
        self.status.send_modify(|status| status.total += jobs.len());
        let changed: HashSet<_> =
            jobs.iter().filter_map(|job| if let Job::Changed(id, _) = job { Some(*id) } else { None }).collect();
        // Nobody waits for them: not in the figures of the scan.
        jobs.extend(
            tracks
                .iter()
                .filter(|track| (track.cover_source.is_none() || !track.analysed) && track.error.is_none())
                .filter(|track| !changes.gone.contains(&track.id) && !changed.contains(&track.id))
                .map(|track| {
                    Job::Complete(Incomplete {
                        id: track.id,
                        path: track.path.clone(),
                        fingerprint: track.fingerprint.clone(),
                        cover: track.cover_source.is_none(),
                        points: !track.analysed,
                    })
                }),
        );
        let moved = Arc::new(moved);
        // Half of the processor at most: the stream needs the rest.
        let limit = std::thread::available_parallelism().map_or(1, |cores| cores.get() / 2).clamp(1, 4);
        let folders = Folders { media: self.media.clone(), covers: covers::folder(), waveforms: waveforms::folder() };
        let folders = Arc::new(folders);
        let mut running = JoinSet::new();
        loop {
            while running.len() < limit
                && let Some(job) = jobs.pop_front()
            {
                let (folders, moved) = (folders.clone(), moved.clone());
                running.spawn_blocking(move || read(&folders, job, &moved));
            }
            let Some(outcome) = running.join_next().await else { break };
            match outcome? {
                Outcome::Completed { job, cover, points } => {
                    complete(job, cover, points).await?;
                    continue;
                }
                Outcome::Moved { file, fingerprint } => match moved.get(&fingerprint) {
                    Some(id) if gone.remove(id) => {
                        relocate(*id, file).await?;
                        self.status.send_modify(|status| status.moved += 1);
                    }
                    // A second copy of the same file.
                    _ => {
                        jobs.push_back(Job::New { file, may_have_moved: false });
                        continue;
                    }
                },
                Outcome::Read { job, content } => {
                    let failed = content.error.is_some();
                    let added = matches!(job, Job::New { .. });
                    store(self.station_id, job, content).await?;
                    self.status.send_modify(|status| {
                        status.added += usize::from(added);
                        status.updated += usize::from(!added);
                        status.failed += usize::from(failed);
                    });
                }
            }
            self.status.send_modify(|status| status.done += 1);
        }
        let newly_missing: Vec<_> = gone.difference(&missing).copied().collect();
        self.status.send_modify(|status| status.missing += newly_missing.len());
        set_missing(newly_missing, true).await
    }

    /// Put a file sent by someone in the folder of its category. Returns its path in the music folder.
    pub fn receive(&self, name: &str, content: &Path, category: Category) -> Result<String> {
        let refused = |reason: &str| Error::Config(format!("{name}: {reason}"));
        let failed = |e: std::io::Error| Error::Storage(format!("cannot store {name}: {e}"));
        // The name comes from a browser: keep nothing that could lead out of the folder.
        let clean: String = Path::new(&name.replace('\\', "/"))
            .file_name()
            .map(|name| name.to_string_lossy().chars().filter(|c| !c.is_control()).collect())
            .unwrap_or_default();
        let clean = clean.trim().trim_start_matches('.');
        if !fadrcast_engine::files::is_audio(Path::new(clean)) || clean.len() > 200 {
            return Err(refused("not an audio file"));
        }
        read_tags(content).map_err(|_| refused("not an audio file"))?;
        let folder = self.media.join(category.folder());
        std::fs::create_dir_all(&folder).map_err(failed)?;
        // Hidden until it is complete, so that a scan does not see half a file.
        let temporary = folder.join(format!(".{:016x}.part", fastrand::u64(..)));
        std::fs::copy(content, &temporary).map_err(failed)?;
        // Uploads are private; the engine may run as someone else.
        std::fs::set_permissions(&temporary, std::fs::Permissions::from_mode(0o644)).map_err(failed)?;
        place(&self.media, &temporary, category.folder(), clean)
    }
}

/// Give a complete file its name in a folder of the music folder, or the next free one. Returns its path there.
pub fn place(media: &Path, temporary: &Path, folder: &str, name: &str) -> Result<String> {
    let failed = |e: std::io::Error| Error::Storage(format!("cannot store {name}: {e}"));
    let (stem, extension) = name.rsplit_once('.').unwrap_or((name, ""));
    let mut stored = Err(Error::Config(format!("{name}: too many files have this name")));
    for copy in 1..1000 {
        let path = if copy == 1 { format!("{folder}/{name}") } else { format!("{folder}/{stem} ({copy}).{extension}") };
        // Unlike a rename, a hard link never replaces an existing file.
        match std::fs::hard_link(temporary, media.join(&path)) {
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
            linked => {
                stored = linked.map(|()| path).map_err(failed);
                break;
            }
        }
    }
    let _ = std::fs::remove_file(temporary);
    stored
}

/// Whether a file that comes from another site can be played from one end to the other.
pub fn is_sound(file: &Path) -> bool {
    guarded(|| read_tags(file)).is_ok() && guarded(|| analyse(file)).is_ok_and(|found| found.loudness.duration_ms > 0)
}

fn find(media: &Path, except: &[PathBuf]) -> Result<Vec<FoundFile>> {
    let mut found = Vec::new();
    for file in audio_files(media, except)? {
        // A name that is not valid text cannot be stored nor given to the engine.
        let Some(path) = file.strip_prefix(media).ok().and_then(Path::to_str) else {
            tracing::warn!(file = %file.display(), "file ignored: its name is not valid text");
            continue;
        };
        // It may vanish between the two calls.
        let Ok(details) = file.metadata() else { continue };
        let modified = details.modified().ok().and_then(|at| at.duration_since(std::time::UNIX_EPOCH).ok());
        found.push(FoundFile {
            path: path.to_owned(),
            size: i64::try_from(details.len()).unwrap_or(i64::MAX),
            modified: modified.map_or(0, |at| at.as_secs() as i64),
        });
    }
    Ok(found)
}

fn read(folders: &Folders, job: Job, moved: &HashMap<String, i64>) -> Outcome {
    let file = match job {
        Job::New { ref file, .. } | Job::Changed(_, ref file) => folders.media.join(&file.path),
        Job::Complete(job) => {
            let file = folders.media.join(&job.path);
            let cover = if job.cover { find_cover(&file, &folders.covers) } else { None };
            let points = job.points.then(|| listen(&file, &job.fingerprint, folders).ok()).flatten();
            return Outcome::Completed { job, cover, points: points.map_or(Points::default(), |(_, points)| points) };
        }
    };
    let print = fingerprint(&file);
    if let (Job::New { file, may_have_moved: true }, Ok(print)) = (&job, &print)
        && moved.contains_key(print)
    {
        return Outcome::Moved { file: file.clone(), fingerprint: print.clone() };
    }
    let content = print.and_then(|print| {
        let tags = guarded(|| read_tags(&file))?;
        let heard = listen(&file, &print, folders);
        if tags.duration_ms == 0
            && let Err(error) = heard
        {
            return Err(error);
        }
        let (loudness, points) = heard.ok().unzip();
        let cover = find_cover(&file, &folders.covers);
        let points = points.unwrap_or_default();
        Ok(Content { fingerprint: print, tags, loudness, points, cover, error: None })
    });
    let content = content.unwrap_or_else(|error| Content {
        fingerprint: fingerprint(&file).unwrap_or_default(),
        tags: Tags::default(),
        loudness: None,
        points: Points::default(),
        cover: None,
        error: Some(error.to_string()),
    });
    Outcome::Read { job, content }
}

/// Files come from anywhere: a decoder that gives up on one must not end the scan.
fn guarded<T>(read: impl FnOnce() -> Result<T>) -> Result<T> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(read))
        .unwrap_or_else(|_| Err(Error::Storage("the content of the file is broken".into())))
}

/// Decode a file: how loud it is and where it starts and ends. What it looks like is kept.
fn listen(file: &Path, fingerprint: &str, folders: &Folders) -> Result<(Loudness, Points)> {
    let analysis = guarded(|| analyse(file))?;
    if let Err(error) = waveforms::keep(&folders.waveforms, fingerprint, &analysis.waveform) {
        tracing::warn!(file = %file.display(), %error, "waveform not kept");
    }
    Ok((analysis.loudness, analysis.points))
}

/// Add what was not looked for when a track was imported.
async fn complete(job: Incomplete, cover: Option<String>, points: Points) -> laravel::Result<()> {
    let id = job.id;
    if job.cover {
        // Someone may have chosen one since the scan started.
        db::query!("UPDATE tracks SET cover = {cover}, cover_source = 'file' WHERE id = {id} AND cover_source IS NULL")
            .update()
            .await?;
    }
    if job.points
        && let Some(mut track) = Track::find(id).await?
    {
        let merged = merge(*track.points, &track.points_by_hand, points, track.duration_ms);
        update!(track { points: merged, points_found: points, analysed: true }).await?;
    }
    Ok(())
}

/// Keep the image inside an audio file, if there is one. A broken one does not prevent it from playing.
fn find_cover(file: &Path, covers: &Path) -> Option<String> {
    let kept = std::panic::catch_unwind(|| read_cover(file).map(|image| covers::keep(covers, &image)));
    match kept {
        Ok(kept) => kept?.inspect_err(|error| tracing::warn!(file = %file.display(), %error, "cover ignored")).ok(),
        Err(_) => None,
    }
}

async fn store(station_id: i64, job: Job, content: Content) -> laravel::Result<()> {
    let Content { fingerprint, tags, loudness, points, cover, error } = content;
    let duration_ms = loudness.map_or(tags.duration_ms, |loudness| loudness.duration_ms);
    let peak = loudness.map(|loudness| loudness.peak);
    let loudness = loudness.and_then(|loudness| loudness.integrated);
    let (id, file) = match job {
        Job::New { file, .. } => {
            let title = tags.title.unwrap_or_else(|| title_from_path(Path::new(&file.path)));
            create!(Track {
                station_id,
                category: Category::of(&file.path).unwrap_or_default(),
                path: file.path,
                title,
                artist: tags.artist,
                album: tags.album,
                genre: tags.genre,
                duration_ms,
                loudness,
                peak,
                points,
                points_found: points,
                analysed: true,
                size: file.size,
                modified_at: file.modified,
                fingerprint,
                cover,
                cover_source: "file",
                error,
                added_at: now(),
            })
            .await?;
            return Ok(());
        }
        Job::Changed(id, file) => (id, file),
        Job::Complete(_) => return Ok(()),
    };
    // Someone may have edited it since the scan started.
    let Some(mut track) = Track::find(id).await? else { return Ok(()) };
    if !track.edited && error.is_none() {
        let title = tags.title.unwrap_or_else(|| title_from_path(Path::new(&file.path)));
        update!(track { title, artist: tags.artist, album: tags.album, genre: tags.genre }).await?;
    }
    if track.cover_source.as_deref() != Some("hand") {
        update!(track { cover, cover_source: "file" }).await?;
    }
    let merged = merge(*track.points, &track.points_by_hand, points, duration_ms);
    update!(track {
        duration_ms,
        loudness,
        peak,
        points: merged,
        points_found: points,
        analysed: true,
        size: file.size,
        modified_at: file.modified,
        fingerprint,
        error,
        missing: false
    })
    .await?;
    Ok(())
}

async fn relocate(id: i64, file: FoundFile) -> laravel::Result<()> {
    let Some(mut track) = Track::find(id).await? else { return Ok(()) };
    // A title made from the name of the file follows it.
    let from_name = !track.edited && track.title == title_from_path(Path::new(&track.path));
    let title = if from_name { title_from_path(Path::new(&file.path)) } else { track.title.clone() };
    // Taken from the folder of a category to that of another one. Elsewhere, the choice made here stays.
    let category = Category::of(&file.path).filter(|new| Category::of(&track.path) != Some(*new));
    let category = category.unwrap_or(track.category);
    let changed = category != track.category;
    update!(track { title, path: file.path, size: file.size, modified_at: file.modified, missing: false }).await?;
    if changed {
        sort(vec![id], category).await?;
    }
    Ok(())
}

/// Move tracks to a category, out of the playlists of the others. Returns the names of those playlists.
pub async fn sort(ids: Vec<i64>, category: Category) -> laravel::Result<Vec<String>> {
    #[derive(db::FromRow)]
    struct Name {
        name: String,
    }
    let mut names = BTreeSet::new();
    db::transaction(async |_| {
        for ids in ids.chunks(1000) {
            if category == Category::Podcast {
                // The days and the hours of an ad mean nothing there.
                db::query!("UPDATE tracks SET periods = '[]' WHERE id IN ({...ids}) AND category = 'ad'")
                    .update()
                    .await?;
            }
            db::query!("UPDATE tracks SET category = {category} WHERE id IN ({...ids})").update().await?;
            let left = db::query!(
                "SELECT DISTINCT name FROM playlists JOIN playlist_tracks ON playlist_id = playlists.id
                 WHERE category <> {category} AND track_id IN ({...ids})"
            );
            names.extend(left.select_as::<Name>().await?.into_iter().map(|row| row.name));
            db::query!(
                "DELETE FROM playlist_tracks WHERE track_id IN ({...ids})
                 AND playlist_id IN (SELECT id FROM playlists WHERE category <> {category})"
            )
            .delete()
            .await?;
        }
        Ok(())
    })
    .await?;
    Ok(names.into_iter().collect())
}

/// Delete files from the music folder, then forget their tracks. Returns those the server could not delete.
pub async fn delete(media: PathBuf, tracks: Vec<Track>) -> laravel::Result<Vec<String>> {
    let files: Vec<_> = tracks.into_iter().map(|track| (track.id, track.path)).collect();
    let (gone, kept) = laravel::task::spawn_blocking(move || {
        let (mut gone, mut kept) = (Vec::new(), Vec::new());
        for (id, path) in files {
            match std::fs::remove_file(media.join(&path)) {
                Err(error) if error.kind() != std::io::ErrorKind::NotFound => {
                    tracing::warn!(%error, path, "cannot delete a file");
                    kept.push(path);
                }
                _ => gone.push(id),
            }
        }
        (gone, kept)
    })
    .await?;
    for ids in gone.chunks(1000) {
        db::query!("DELETE FROM tracks WHERE id IN ({...ids})").delete().await?;
    }
    Ok(kept)
}

async fn set_missing(ids: Vec<i64>, missing: bool) -> laravel::Result<()> {
    for ids in ids.chunks(1000) {
        db::query!("UPDATE tracks SET missing = {missing} WHERE id IN ({...ids})").update().await?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{Playlist, PlaylistTrack, Point};
    use crate::testing::station;
    use laravel::testing::prelude::*;

    struct Folder(PathBuf);

    impl Folder {
        fn new(name: &str) -> Self {
            let folder = std::env::temp_dir().join(format!("fadrcast-library-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&folder);
            std::fs::create_dir_all(&folder).unwrap();
            Self(folder)
        }

        /// A short silent WAV file, different for each `frames`.
        fn sound(&self, path: &str, frames: u32) {
            let mut wav =
                b"RIFF\0\0\0\0WAVEfmt \x10\0\0\0\x01\0\x01\0\x40\x1f\0\0\x80\x3e\0\0\x02\0\x10\0data".to_vec();
            wav.extend((frames * 2).to_le_bytes());
            wav.resize(44 + frames as usize * 2, 0);
            wav[4..8].copy_from_slice(&(36 + frames * 2).to_le_bytes());
            let file = self.0.join(path);
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(file, wav).unwrap();
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    async fn track(path: &str) -> laravel::Result<Track> {
        Track::query().filter(Track::path.eq(path)).first_or_fail().await
    }

    #[laravel::test(app = crate::testing::create)]
    async fn a_scan_follows_the_folder(_app: Application) -> laravel::Result<()> {
        let station = station().await?;
        let folder = Folder::new("follow");
        folder.sound("first-song.wav", 8000);
        folder.sound("sub/second.wav", 16000);
        folder.sound("copy.wav", 16000);
        std::fs::write(folder.0.join("broken.mp3"), "not music")?;
        let library = Library::new(station.id, folder.0.clone());

        let status = library.scan().await?;
        assert_eq!((status.added, status.failed, status.done, status.total), (4, 1, 4, 4), "{status:?}");
        let mut first = track("first-song.wav").await?;
        assert_eq!((first.title.as_str(), first.duration_ms), ("First song", 1000));
        assert!(track("broken.mp3").await?.error.is_some());
        let second = track("sub/second.wav").await?;

        let status = library.scan().await?;
        assert_eq!((status.total, status.missing), (0, 0), "nothing changed: {status:?}");

        // One is edited then replaced, one moves, one disappears.
        update!(first { title: "My title", edited: true }).await?;
        folder.sound("first-song.wav", 4000);
        std::fs::rename(folder.0.join("sub/second.wav"), folder.0.join("moved.wav"))?;
        std::fs::remove_file(folder.0.join("broken.mp3"))?;
        let status = library.scan().await?;
        assert_eq!((status.added, status.updated, status.moved, status.missing), (0, 1, 1, 1), "{status:?}");
        let first = track("first-song.wav").await?;
        assert_eq!((first.title.as_str(), first.duration_ms), ("My title", 500));
        let moved = track("moved.wav").await?;
        assert_eq!((moved.id, moved.title.as_str()), (second.id, "Moved"));
        assert!(track("broken.mp3").await?.missing);

        folder.sound("broken.mp3", 100);
        library.scan().await?;
        assert!(!track("broken.mp3").await?.missing, "it came back");
        assert_eq!(Track::query().count().await?, 4);
        Ok(())
    }

    #[laravel::test(app = crate::testing::create)]
    async fn a_missing_folder_changes_nothing(_app: Application) -> laravel::Result<()> {
        let station = station().await?;
        let folder = Folder::new("unplugged");
        folder.sound("song.wav", 100);
        Library::new(station.id, folder.0.clone()).scan().await?;
        std::fs::remove_dir_all(&folder.0)?;
        let status = Library::new(station.id, folder.0.clone()).scan().await?;
        assert!(status.message.is_some() && !status.running);
        assert!(!track("song.wav").await?.missing);
        Ok(())
    }

    #[laravel::test(app = crate::testing::create)]
    async fn a_cover_chosen_by_hand_stays(_app: Application) -> laravel::Result<()> {
        let station = station().await?;
        let folder = Folder::new("cover");
        use lofty::file::{AudioFile, TaggedFileExt};
        folder.sound("song.wav", 100);
        let file = folder.0.join("song.wav");
        let mut tagged = lofty::read_from_path(&file).unwrap();
        let mut tag = lofty::tag::Tag::new(lofty::tag::TagType::Id3v2);
        let picture = lofty::picture::Picture::unchecked(crate::testing::PIXEL.to_vec()).build();
        tag.push_picture(picture);
        tagged.insert_tag(tag);
        tagged.save_to_path(&file, lofty::config::WriteOptions::default()).unwrap();
        folder.sound("bare.wav", 200);
        let library = Library::new(station.id, folder.0.clone());
        library.scan().await?;
        let mut song = track("song.wav").await?;
        let found = song.cover.clone().expect("the image of the file");
        assert_eq!(track("bare.wav").await?.cover, None);

        // Imported by a version without covers.
        update!(song { cover: None::<String>, cover_source: None::<String> }).await?;
        assert_eq!(library.scan().await?.total, 0);
        let mut song = track("song.wav").await?;
        assert_eq!(song.cover.as_ref(), Some(&found));

        // Removed by hand, then the file changes.
        update!(song { cover: None::<String>, cover_source: "hand" }).await?;
        std::fs::File::options().write(true).open(&file)?.set_modified(std::time::UNIX_EPOCH)?;
        assert_eq!(library.scan().await?.updated, 1);
        assert_eq!(track("song.wav").await?.cover, None);
        Ok(())
    }

    #[laravel::test(app = crate::testing::create)]
    async fn points_chosen_by_hand_stay(_app: Application) -> laravel::Result<()> {
        let station = station().await?;
        let folder = Folder::new("points");
        folder.sound("song.wav", 80_000);
        // Two seconds of noise in the middle of the silence.
        let file = folder.0.join("song.wav");
        let mut wav = std::fs::read(&file)?;
        for sample in 32_000..48_000 {
            wav[44 + sample * 2 + 1] = if sample % 8 < 4 { 0x20 } else { 0xe0 };
        }
        std::fs::write(&file, &wav)?;
        let library = Library::new(station.id, folder.0.clone());
        library.scan().await?;
        let mut song = track("song.wav").await?;
        let found = *song.points;
        assert!((3900..=4000).contains(&found.start.unwrap()), "{found:?}");
        assert!((6000..=6100).contains(&found.end.unwrap()), "{found:?}");
        assert!(waveforms::folder().join(&song.fingerprint).is_file());

        // Imported by a version without points.
        update!(song { points: Points::default(), points_found: Points::default(), analysed: false }).await?;
        assert_eq!(library.scan().await?.total, 0);
        let mut song = track("song.wav").await?;
        assert_eq!(*song.points, found);

        // The start is chosen, the end removed, then the file changes.
        let chosen = Points { start: Some(1500), end: None, ..found };
        update!(song { points: chosen, points_by_hand: vec![Point::Start, Point::End] }).await?;
        std::fs::File::options().write(true).open(&file)?.set_modified(std::time::UNIX_EPOCH)?;
        assert_eq!(library.scan().await?.updated, 1);
        let song = track("song.wav").await?;
        assert_eq!((*song.points, *song.points_found), (chosen, found));
        Ok(())
    }

    #[laravel::test(app = crate::testing::create)]
    async fn the_folder_of_a_file_tells_its_category(_app: Application) -> laravel::Result<()> {
        let station = station().await?;
        let folder = Folder::new("category");
        folder.sound("Ads/shop.wav", 100);
        folder.sound("rock/ads/song.wav", 200);
        folder.sound("jingles.wav", 300);
        let library = Library::new(station.id, folder.0.clone());
        library.scan().await?;
        assert_eq!(track("Ads/shop.wav").await?.category, Category::Ad);
        assert_eq!(track("rock/ads/song.wav").await?.category, Category::Music, "only the first folder counts");
        let song = track("jingles.wav").await?;
        assert_eq!(song.category, Category::Music);

        // The choice made in the interface survives a scan and a move, until the folder says otherwise.
        let playlist = create!(Playlist { station_id: station.id, name: "Rock" }).await?;
        create!(PlaylistTrack { playlist_id: playlist.id, track_id: song.id, position: 0 }).await?;
        assert_eq!(sort(vec![song.id], Category::Jingle).await?, ["Rock"]);
        assert_eq!(PlaylistTrack::query().count().await?, 0);
        std::fs::rename(folder.0.join("jingles.wav"), folder.0.join("other.wav"))?;
        library.scan().await?;
        assert_eq!(track("other.wav").await?.category, Category::Jingle);
        std::fs::create_dir(folder.0.join("podcasts"))?;
        std::fs::rename(folder.0.join("other.wav"), folder.0.join("podcasts/other.wav"))?;
        library.scan().await?;
        assert_eq!(track("podcasts/other.wav").await?.category, Category::Podcast);
        Ok(())
    }

    #[test]
    fn received_files_stay_in_the_folder_and_replace_nothing() {
        let folder = Folder::new("receive");
        folder.sound("sent", 100);
        let library = Library::new(1, folder.0.clone());
        let sent = folder.0.join("sent");
        assert_eq!(library.receive("../../etc/song.wav", &sent, Category::Music).unwrap(), "music/song.wav");
        assert_eq!(library.receive("song.wav", &sent, Category::Music).unwrap(), "music/song (2).wav");
        assert!(library.receive("song.sh", &sent, Category::Music).is_err());
        std::fs::write(&sent, "not music").unwrap();
        assert!(library.receive("fake.mp3", &sent, Category::Ad).is_err());
        assert_eq!(std::fs::read_dir(folder.0.join("music")).unwrap().count(), 2, "nothing left behind");
    }
}
