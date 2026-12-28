// SPDX-License-Identifier: AGPL-3.0-only
use laravel::model::model;

/// Something that went on air.
#[model]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "api.ts"))]
pub struct Play {
    pub id: i64,
    pub station_id: i64,
    pub track_id: Option<i64>,
    pub playlist_id: Option<i64>,
    /// The slot of the schedule at that time, if it chose what played.
    #[serde(skip)]
    pub slot_id: Option<i64>,
    /// `music`, `jingle`, `podcast`, `ad`, `filler` or `live`.
    #[cfg_attr(test, ts(type = "Category | \"live\""))]
    pub kind: String,
    /// Name of the interruption that asked for it.
    pub interruption: Option<String>,
    pub title: String,
    pub artist: Option<String>,
    #[serde(skip)]
    pub path: String,
    pub started_at: i64,
    pub ended_at: Option<i64>,
    /// Listening time, departures and usual departures, once the listenings are deleted.
    #[serde(skip)]
    pub audience_seconds: Option<i64>,
    #[serde(skip)]
    pub audience_departures: Option<i64>,
    #[serde(skip)]
    pub audience_expected: Option<f64>,
}

impl Play {
    /// Whether it only passes the time: listeners see the station, not the file.
    pub fn is_filler(&self) -> bool {
        self.kind == "filler" && self.interruption.is_none()
    }
}
