// SPDX-License-Identifier: AGPL-3.0-only
use laravel::db::Condition;
use laravel::model::model;

/// A file of the music folder.
#[model]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "api.ts"))]
pub struct Track {
    pub id: i64,
    #[serde(skip)]
    pub station_id: i64,
    /// Relative to the music folder of the station.
    pub path: String,
    pub title: String,
    pub artist: Option<String>,
    pub album: Option<String>,
    pub genre: Option<String>,
    #[default]
    pub duration_ms: i64,
    /// In LUFS.
    pub loudness: Option<f64>,
    /// In dBTP.
    pub peak: Option<f64>,
    pub size: i64,
    pub modified_at: i64,
    #[serde(skip)]
    pub fingerprint: String,
    /// Why the file cannot be played.
    pub error: Option<String>,
    #[default]
    pub missing: bool,
    /// Corrected by hand: a scan leaves the texts alone.
    #[default]
    pub edited: bool,
    pub chosen_at: Option<i64>,
    pub added_at: i64,
}

impl Track {
    pub fn is_playable() -> Condition {
        Self::missing.eq(false) & Self::error.is_null()
    }
}
