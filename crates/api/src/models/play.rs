// SPDX-License-Identifier: AGPL-3.0-only
use fadrcast_schedule::Eased;
use laravel::db::Json;
use laravel::model::model;
use serde::{Deserialize, Serialize};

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
    /// Unknown for a live, and for what went on air before Fadrcast kept it.
    #[cfg_attr(test, ts(as = "Option<Reason>"))]
    pub reason: Option<Json<Reason>>,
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

/// Why something went on air at that time.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "api.ts"))]
pub struct Reason {
    pub rule: Rule,
    /// Name of the clock on air. Nothing: the station plays all its music.
    pub clock: Option<String>,
    /// Which one of its steps, from 1. Nothing: none of them had anything to play.
    pub step: Option<usize>,
    pub playlist: Option<String>,
    /// When the same file last went on air. Nothing: never, or it did not matter.
    pub heard_at: Option<i64>,
    /// There was not enough music to keep the gaps of the station.
    pub eased: Option<Eased>,
    /// Seconds before something that starts on time: it had to be short.
    pub room: Option<i64>,
}

impl Reason {
    pub fn new(rule: Rule) -> Self {
        Self { rule, clock: None, step: None, playlist: None, heard_at: None, eased: None, room: None }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "api.ts"))]
pub enum Rule {
    /// At random, among those heard the longest ago.
    Shuffle,
    /// After the last one of its playlist.
    Order,
    /// The last one that came out.
    Latest,
    /// Someone chose it among those to come.
    Hand,
    Interruption,
    Filler,
}
