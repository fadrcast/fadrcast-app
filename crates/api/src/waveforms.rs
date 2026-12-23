// SPDX-License-Identifier: AGPL-3.0-only
//! What files look like, kept in files named after their content. Lost ones are made again when needed.

use crate::config::Radio;
use fadrcast_core::Result;
use fadrcast_engine::files::write_atomic;
use laravel::db;
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

pub fn folder() -> PathBuf {
    let config = laravel::config();
    config.section::<Radio>().data(&config.app).join("waveforms")
}

pub fn keep(folder: &Path, fingerprint: &str, waveform: &[u8]) -> Result<()> {
    write_atomic(&folder.join(fingerprint), waveform, 0o644)
}

/// Delete those of files that changed or that nobody has any more.
pub async fn sweep() -> laravel::Result<()> {
    #[derive(db::FromRow)]
    struct Row {
        fingerprint: String,
    }
    let folder = folder();
    if !folder.exists() {
        return Ok(());
    }
    // Before the files are listed: a scan may add one meanwhile.
    let present: Vec<_> = fs::read_dir(&folder)?.collect::<std::io::Result<_>>()?;
    let used = db::query!("SELECT DISTINCT fingerprint FROM tracks").select_as::<Row>().await?;
    let used: HashSet<_> = used.into_iter().map(|row| row.fingerprint).collect();
    for file in present {
        let age = file.metadata()?.modified()?.elapsed().unwrap_or_default();
        if !used.contains(&*file.file_name().to_string_lossy()) && age.as_secs() > 3600 {
            fs::remove_file(file.path())?;
        }
    }
    Ok(())
}
