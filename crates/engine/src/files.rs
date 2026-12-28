// SPDX-License-Identifier: AGPL-3.0-only
//! Files handed over to the audio engine.

use fadrcast_core::{Error, Result};
use std::io::Write;
use std::path::{Path, PathBuf};

const AUDIO_EXTENSIONS: [&str; 8] = ["mp3", "flac", "ogg", "opus", "m4a", "aac", "wav", "aiff"];

pub fn is_audio(path: &Path) -> bool {
    path.extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| AUDIO_EXTENSIONS.contains(&extension.to_lowercase().as_str()))
}

/// A WAV file with nothing to hear, this many seconds long.
pub fn silence(seconds: u32) -> Vec<u8> {
    const RATE: u32 = 8000;
    let size = seconds * RATE * 2;
    let mut file = Vec::with_capacity(44 + size as usize);
    file.extend(b"RIFF");
    file.extend((36 + size).to_le_bytes());
    file.extend(b"WAVEfmt ");
    file.extend(16u32.to_le_bytes());
    // Not compressed, mono.
    file.extend([1u16, 1].map(u16::to_le_bytes).concat());
    file.extend([RATE, RATE * 2].map(u32::to_le_bytes).concat());
    // Two bytes per sample, of 16 bits.
    file.extend([2u16, 16].map(u16::to_le_bytes).concat());
    file.extend(b"data");
    file.extend(size.to_le_bytes());
    file.resize(44 + size as usize, 0);
    file
}

/// Every audio file under `dir`, subfolders included, sorted by path. Hidden files are skipped, and so are
/// the folders of `except`.
pub fn audio_files(dir: &Path, except: &[PathBuf]) -> Result<Vec<PathBuf>> {
    let unreadable = |folder: &Path, e| Error::Config(format!("cannot read {}: {e}", folder.display()));
    let mut files = Vec::new();
    let mut pending = vec![dir.to_owned()];
    while let Some(folder) = pending.pop() {
        for entry in std::fs::read_dir(&folder).map_err(|e| unreadable(&folder, e))? {
            let entry = entry.map_err(|e| unreadable(&folder, e))?;
            if entry.file_name().to_string_lossy().starts_with('.') {
                continue;
            }
            let path = entry.path();
            // Symbolic links to folders are not followed: they could loop.
            if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
                if !except.contains(&path) {
                    pending.push(path);
                }
            } else if is_audio(&path) && path.is_file() {
                files.push(path);
            }
        }
    }
    files.sort();
    Ok(files)
}

/// Write an M3U playlist of these files. Returns the number of tracks.
pub fn write_playlist(files: &[PathBuf], playlist: &Path) -> Result<usize> {
    let mut content = String::from("#EXTM3U\n");
    let mut count = 0;
    for file in files {
        // A line break in a file name would add a bogus entry.
        match file.to_str() {
            Some(path) if !path.contains(['\n', '\r']) => {
                content.push_str(path);
                content.push('\n');
                count += 1;
            }
            _ => tracing::warn!(file = %file.display(), "file ignored: its name does not fit in a playlist"),
        }
    }
    if count == 0 {
        return Err(Error::Config("there is no music to play yet".into()));
    }
    write_atomic(playlist, content, 0o644)?;
    Ok(count)
}

/// Write to a temporary file, then rename it: a reader never sees a half-written file.
pub fn write_atomic(path: &Path, content: impl AsRef<[u8]>, mode: u32) -> Result<()> {
    use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};

    let failed = |e: std::io::Error| Error::Storage(format!("cannot write {}: {e}", path.display()));
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder).map_err(failed)?;
    }
    let mut temporary = path.as_os_str().to_owned();
    temporary.push(".tmp");
    let temporary = PathBuf::from(temporary);
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(mode)
        .open(&temporary)
        .map_err(failed)?;
    file.set_permissions(std::fs::Permissions::from_mode(mode)).map_err(failed)?;
    file.write_all(content.as_ref()).map_err(failed)?;
    file.sync_all().map_err(failed)?;
    std::fs::rename(&temporary, path).map_err(failed)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("fadrcast-files-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("sub")).unwrap();
        dir
    }

    #[test]
    fn playlist_lists_audio_files_of_subfolders() {
        let dir = folder("list");
        for file in ["b.mp3", "sub/a \"quoted\".FLAC", "notes.txt", ".hidden.mp3"] {
            std::fs::write(dir.join(file), "").unwrap();
        }
        let playlist = dir.join("out/list.m3u");
        assert_eq!(write_playlist(&audio_files(&dir, &[]).unwrap(), &playlist).unwrap(), 2);
        let content = std::fs::read_to_string(&playlist).unwrap();
        let expected = format!("#EXTM3U\n{0}/b.mp3\n{0}/sub/a \"quoted\".FLAC\n", dir.display());
        assert_eq!(content, expected);
    }

    #[test]
    fn nothing_to_play_or_a_missing_folder_is_a_clear_error() {
        let dir = folder("empty");
        let playlist = dir.join("list.m3u");
        let error = write_playlist(&[], &playlist).unwrap_err().to_string();
        assert!(error.contains("no music"), "{error}");
        let error = audio_files(&dir.join("missing"), &[]).unwrap_err().to_string();
        assert!(error.contains("cannot read"), "{error}");
        assert!(!playlist.exists());
    }
}
