// SPDX-License-Identifier: AGPL-3.0-only
//! Images of tracks and stations, kept in files named after their content: the same one is there only once.

use crate::config::Radio;
use fadrcast_core::{Error, Result};
use fadrcast_engine::files::write_atomic;
use fadrcast_library::{fingerprint_of, render_cover};
use laravel::config::Section;
use laravel::config::app::App;
use laravel::db;
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, SystemTime};

/// Where they are, next to the other files made by Fadrcast.
pub fn folder() -> PathBuf {
    let config = laravel::config();
    config.section::<Radio>().data(&config.app).join("covers")
}

fn files(id: &str) -> [String; 2] {
    [format!("{id}.jpg"), format!("{id}-small.jpg")]
}

/// Whether this is the name of an image, and not a way out of the folder.
pub fn is_name(name: &str) -> bool {
    let id = name.strip_suffix(".jpg").map(|id| id.strip_suffix("-small").unwrap_or(id));
    id.is_some_and(|id| id.len() == 64 && id.bytes().all(|c| c.is_ascii_hexdigit()))
}

/// Keep an image. Returns its identifier.
pub fn keep(folder: &Path, image: &[u8]) -> Result<String> {
    // An album has the same image in every track, and they are read at the same time.
    static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());
    let _guard = ONE_AT_A_TIME.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let id = fingerprint_of(image);
    let [large, small] = files(&id).map(|name| folder.join(name));
    if large.exists() && small.exists() {
        // Used again: too young to be swept.
        let failed = |e: std::io::Error| Error::Storage(format!("cannot write {}: {e}", large.display()));
        fs::File::options()
            .write(true)
            .open(&large)
            .and_then(|file| file.set_modified(SystemTime::now()))
            .map_err(failed)?;
        return Ok(id);
    }
    let cover = render_cover(image)?;
    write_atomic(&small, &cover.small, 0o644)?;
    write_atomic(&large, &cover.large, 0o644)?;
    Ok(id)
}

/// Delete the images nobody uses any more, and copy the others next to those of the database.
pub async fn sweep(app: Section<App>) -> laravel::Result<()> {
    #[derive(db::FromRow)]
    struct Row {
        cover: String,
    }
    let folder = folder();
    if !folder.exists() {
        return Ok(());
    }
    let used = db::query!(
        "SELECT cover FROM tracks WHERE cover IS NOT NULL UNION SELECT cover FROM stations WHERE cover IS NOT NULL
         UNION SELECT cover FROM podcasts WHERE cover IS NOT NULL"
    )
    .select_as::<Row>()
    .await?;
    let used: HashSet<_> = used.into_iter().flat_map(|row| files(&row.cover)).collect();
    let copies = app.storage_path("app/backups/covers");
    laravel::task::spawn_blocking(move || clean(&folder, &copies, &used)).await??;
    Ok(())
}

fn clean(folder: &Path, copies: &Path, used: &HashSet<String>) -> std::io::Result<()> {
    fs::create_dir_all(copies)?;
    for entry in fs::read_dir(folder)? {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().into_owned();
        let copy = copies.join(&name);
        if used.contains(&name) {
            // Images never change: the same file under a second name takes no room.
            if !copy.exists() && fs::hard_link(entry.path(), &copy).is_err() {
                fs::copy(entry.path(), &copy)?;
            }
            continue;
        }
        // A recent one may be about to be used.
        let age = entry.metadata()?.modified()?.elapsed().unwrap_or_default();
        if age > Duration::from_secs(24 * 3600) {
            fs::remove_file(entry.path())?;
            let _ = fs::remove_file(copy);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_image_is_kept_once_and_swept_when_nobody_uses_it() {
        let root = std::env::temp_dir().join(format!("fadrcast-covers-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let (folder, copies) = (root.join("covers"), root.join("backups"));
        let used = keep(&folder, crate::testing::PIXEL).unwrap();
        assert_eq!(keep(&folder, crate::testing::PIXEL).unwrap(), used);
        assert!(files(&used).iter().all(|name| is_name(name)));
        assert!(!is_name("../../etc/passwd.jpg") && !is_name("abc.jpg"));

        let count = |folder: &Path| fs::read_dir(folder).unwrap().count();
        for name in ["old.jpg", "new.jpg"] {
            fs::write(folder.join(name), "").unwrap();
        }
        let old = SystemTime::now() - Duration::from_secs(48 * 3600);
        fs::File::options().write(true).open(folder.join("old.jpg")).unwrap().set_modified(old).unwrap();
        clean(&folder, &copies, &files(&used).into()).unwrap();
        assert_eq!((count(&folder), count(&copies)), (3, 2), "the old one is gone");
        fs::remove_dir_all(&root).unwrap();
    }
}
