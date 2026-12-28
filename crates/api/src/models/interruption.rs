// SPDX-License-Identifier: AGPL-3.0-only
use super::StepMode;
use fadrcast_schedule::Recurrence;
use laravel::db::Json;
use laravel::model::model;
use laravel::prelude::*;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};

/// Something that plays at a given time, over the clocks.
#[model]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "api.ts"))]
pub struct Interruption {
    pub id: i64,
    pub station_id: i64,
    pub name: String,
    #[default]
    pub active: bool,
    /// Whether the schedule of the public API shows it.
    #[default]
    pub public: bool,
    /// From 0 (Monday) to 6 (Sunday).
    #[cfg_attr(test, ts(type = "number[]"))]
    pub days: Json<Vec<u8>>,
    /// Minutes since midnight.
    pub starts_at: i64,
    /// Minutes between two times, until this minute of the day. Before the start, it is on the next day.
    pub every: Option<i64>,
    pub until: Option<i64>,
    /// Cut the track on air, or wait for its end.
    #[default]
    pub on_time: bool,
    /// What plays: a file, some of a playlist, or the ads of the moment.
    pub track_id: Option<i64>,
    pub playlist_id: Option<i64>,
    #[default]
    pub ads: bool,
    /// The longest its ads may last, without the intro and the outro.
    pub max_seconds: Option<i64>,
    #[default]
    pub count: i64,
    #[default]
    pub mode: StepMode,
    /// Position in the playlist of the last track played in order.
    #[serde(skip)]
    pub cursor: Option<i64>,
    pub intro_id: Option<i64>,
    pub outro_id: Option<i64>,
    /// Music under the voices, over and over until the last one ends.
    pub bed_id: Option<i64>,
    /// How far under them, in decibels.
    #[default]
    pub bed_below: i64,
    /// Whether it also plays under the intro and the outro.
    #[default]
    pub bed_around: bool,
    /// Seconds it is heard alone, before the first thing it plays under.
    #[default]
    pub bed_ahead: f64,
    /// Which one goes first at the same time.
    #[default]
    pub position: i64,
    /// Unix time of the last one that played or was given up.
    #[default]
    #[serde(skip)]
    pub done_at: i64,
    #[cfg_attr(test, ts(type = "string | null"))]
    pub created_at: Option<Timestamp>,
    #[cfg_attr(test, ts(type = "string | null"))]
    pub updated_at: Option<Timestamp>,
}

impl Interruption {
    pub fn times(&self) -> Recurrence {
        Recurrence {
            days: self.days.0.clone(),
            starts_at: self.starts_at as u32,
            repeat: self.every.zip(self.until).map(|(every, until)| (every as u32, until as u32)),
        }
    }
}

/// An interruption that did not play.
#[model]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "api.ts"))]
pub struct MissedInterruption {
    pub id: i64,
    #[serde(skip)]
    pub station_id: i64,
    pub name: String,
    pub reason: MissReason,
    pub due_at: i64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "api.ts"))]
pub enum MissReason {
    /// Someone had the air.
    Live,
    /// No file could play at that time.
    Empty,
}
