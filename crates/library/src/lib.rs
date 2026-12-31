// SPDX-License-Identifier: AGPL-3.0-only
//! Reads audio files: tags, duration, loudness, and what changed in a folder.

mod analysis;
mod background;
mod cover;
mod feed;
mod tags;

pub use analysis::{Analysis, BLOCKS, LONGEST_MIX_MS, Loudness, Points, analyse, excerpt};
pub use cover::{Cover, read_cover, render_cover};
pub use feed::{Episode, Feed, read_feed};
pub use tags::{Tags, is_mp3, read_tags, title_from_path};

use fadrcast_core::{Error, Result};
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};
use std::path::Path;

/// A file of the library, as the last scan saw it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KnownFile {
    pub id: i64,
    pub path: String,
    pub size: i64,
    pub modified: i64,
}

/// A file found on the disk.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FoundFile {
    /// Relative to the music folder.
    pub path: String,
    pub size: i64,
    pub modified: i64,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Changes {
    /// To read again.
    pub modified: Vec<(i64, FoundFile)>,
    /// New files, or files that moved.
    pub new: Vec<FoundFile>,
    pub gone: Vec<i64>,
    /// On the disk under the same name, whether they changed or not.
    pub present: Vec<i64>,
}

pub fn compare(known: &[KnownFile], found: Vec<FoundFile>) -> Changes {
    let by_path: HashMap<_, _> = known.iter().map(|file| (file.path.as_str(), file)).collect();
    let mut changes = Changes::default();
    let mut seen = HashSet::new();
    for file in found {
        match by_path.get(file.path.as_str()) {
            Some(before) => {
                seen.insert(before.id);
                changes.present.push(before.id);
                if (before.size, before.modified) != (file.size, file.modified) {
                    changes.modified.push((before.id, file));
                }
            }
            None => changes.new.push(file),
        }
    }
    changes.gone = known.iter().map(|file| file.id).filter(|id| !seen.contains(id)).collect();
    changes
}

/// Identifies the content of a file, wherever it is.
pub fn fingerprint(file: &Path) -> Result<String> {
    let failed = |e| Error::Storage(format!("cannot read {}: {e}", file.display()));
    let mut hasher = Sha256::new();
    let mut input = std::fs::File::open(file).map_err(failed)?;
    let mut buffer = vec![0; 128 * 1024];
    loop {
        match std::io::Read::read(&mut input, &mut buffer).map_err(failed)? {
            0 => break,
            read => hasher.update(&buffer[..read]),
        }
    }
    Ok(hex(&hasher.finalize()))
}

/// The same for something already in memory.
pub fn fingerprint_of(content: &[u8]) -> String {
    hex(&Sha256::digest(content))
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(path: &str, modified: i64) -> FoundFile {
        FoundFile { path: path.into(), size: 10, modified }
    }

    #[test]
    fn tells_what_changed_since_the_last_scan() {
        let known: Vec<_> = [(1, "same.mp3"), (2, "edited.mp3"), (3, "gone.mp3")]
            .map(|(id, path)| KnownFile { id, path: path.into(), size: 10, modified: 5 })
            .into();
        let changes = compare(&known, vec![found("same.mp3", 5), found("edited.mp3", 6), found("new.mp3", 7)]);
        assert_eq!(
            changes,
            Changes {
                modified: vec![(2, found("edited.mp3", 6))],
                new: vec![found("new.mp3", 7)],
                gone: vec![3],
                present: vec![1, 2],
            }
        );
    }
}
