// SPDX-License-Identifier: AGPL-3.0-only
//! Copies of the database, taken while the station is on air.

use crate::config::Radio;
use laravel::config::Section;
use laravel::config::app::App;
use laravel::db;
use std::fs;
use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
use std::path::{Path, PathBuf};

const PREFIX: &str = "fadrcast-";
const SUFFIX: &str = ".sqlite";
/// Copies made by the updater.
const BEFORE: &str = "before-";
const KEPT_BEFORE: usize = 2;

/// One copy a day; the oldest ones go. Called every hour, for a server that is not always on.
pub async fn daily(radio: Section<Radio>, app: Section<App>) -> laravel::Result<()> {
    if radio.backup_keep == 0 {
        return Ok(());
    }
    let folder = app.storage_path("app/backups");
    // The copies hold what the database does: accounts, and the pseudonyms of listeners.
    fs::DirBuilder::new().recursive(true).mode(0o700).create(&folder)?;
    let key = app.storage_path("app/statistics.key");
    if key.exists() {
        // Without it, every listener would look new after a restoration.
        fs::copy(key, folder.join("statistics.key"))?;
    }
    let today = laravel::now().timestamp().strftime("%Y-%m-%d").to_string();
    let copy = folder.join(format!("{PREFIX}{today}{SUFFIX}"));
    if copy.exists() {
        return Ok(());
    }
    copy_to(&copy).await?;
    for old in outdated(&folder, radio.backup_keep)? {
        fs::remove_file(old)?;
    }
    // Those made before an update: enough to go back by hand.
    for old in outdated_before(&folder, KEPT_BEFORE)? {
        fs::remove_file(old)?;
    }
    tracing::info!(copy = %copy.display(), "database saved");
    Ok(())
}

/// Write a complete copy of the database, or nothing.
pub async fn copy_to(target: &Path) -> laravel::Result<()> {
    let mut partial = target.as_os_str().to_owned();
    partial.push(".partial");
    let partial = PathBuf::from(partial);
    let _ = fs::remove_file(&partial);
    let path = partial.to_str().ok_or_else(|| laravel::Error::msg("the path of the copy is not valid UTF-8"))?;
    let written = async {
        db::query!("VACUUM INTO {path}").statement().await?;
        fs::set_permissions(&partial, fs::Permissions::from_mode(0o600))?;
        fs::rename(&partial, target)?;
        laravel::Result::Ok(())
    }
    .await;
    if written.is_err() {
        // Often a full disk: give the space back.
        let _ = fs::remove_file(&partial);
    }
    written
}

/// Daily copies beyond the `keep` latest. Anything else in the folder is left alone.
fn outdated(folder: &Path, keep: usize) -> std::io::Result<Vec<PathBuf>> {
    let mut copies: Vec<PathBuf> = fs::read_dir(folder)?
        .filter_map(|entry| Some(entry.ok()?.path()))
        .filter(|path| {
            let name = path.file_name().and_then(|name| name.to_str()).unwrap_or_default();
            name.strip_prefix(PREFIX)
                .and_then(|name| name.strip_suffix(SUFFIX))
                .is_some_and(|day| day.parse::<laravel::time::civil::Date>().is_ok())
        })
        .collect();
    copies.sort();
    copies.truncate(copies.len().saturating_sub(keep));
    Ok(copies)
}

/// Copies made before an update, beyond the `keep` latest.
fn outdated_before(folder: &Path, keep: usize) -> std::io::Result<Vec<PathBuf>> {
    let mut copies: Vec<(std::time::SystemTime, PathBuf)> = fs::read_dir(folder)?
        .filter_map(|entry| {
            let entry = entry.ok()?;
            let name = entry.file_name();
            let name = name.to_str()?;
            let is_one = name.starts_with(BEFORE) && name.ends_with(SUFFIX);
            is_one.then_some((entry.metadata().ok()?.modified().ok()?, entry.path()))
        })
        .collect();
    copies.sort();
    copies.truncate(copies.len().saturating_sub(keep));
    Ok(copies.into_iter().map(|(_, path)| path).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use laravel::Application;

    #[laravel::test(app = crate::testing::create)]
    async fn a_copy_is_complete_and_the_oldest_ones_go(_app: Application) -> laravel::Result<()> {
        crate::testing::station().await?;
        let folder = std::env::temp_dir().join(format!("fadrcast-backup-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        fs::create_dir_all(&folder)?;
        for name in ["fadrcast-2026-01-01.sqlite", "fadrcast-2026-01-02.sqlite", "fadrcast-before.sqlite", "note.txt"] {
            fs::write(folder.join(name), "")?;
        }
        let copy = folder.join("fadrcast-2026-01-03.sqlite");
        copy_to(&copy).await?;
        assert!(fs::read(&copy)?.starts_with(b"SQLite format 3"));
        assert_eq!(fs::metadata(&copy)?.permissions().mode() & 0o777, 0o600);
        assert_eq!(outdated(&folder, 2)?, [folder.join("fadrcast-2026-01-01.sqlite")]);

        // Nowhere to write: an error, and nothing left behind.
        assert!(copy_to(&folder.join("missing/copy.sqlite")).await.is_err());
        fs::remove_dir_all(&folder)?;
        Ok(())
    }
}
