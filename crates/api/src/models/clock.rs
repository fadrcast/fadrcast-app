// SPDX-License-Identifier: AGPL-3.0-only
use laravel::model::model;
use laravel::prelude::*;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};

/// A round of playlists, played again and again for as long as it is on air.
#[model]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "api.ts"))]
pub struct Clock {
    pub id: i64,
    pub station_id: i64,
    pub name: String,
    /// One of the eight of the interface, from 1.
    #[default]
    pub color: i64,
    #[cfg_attr(test, ts(type = "string | null"))]
    pub created_at: Option<Timestamp>,
    #[cfg_attr(test, ts(type = "string | null"))]
    pub updated_at: Option<Timestamp>,
}

/// So many tracks of a playlist, then the next step.
#[model]
pub struct ClockStep {
    pub id: i64,
    pub clock_id: i64,
    pub playlist_id: i64,
    pub position: i64,
    #[default]
    pub count: i64,
    #[default]
    pub mode: StepMode,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "api.ts"))]
pub enum StepMode {
    /// Among those heard the longest ago.
    #[default]
    Shuffle,
    /// In the order of the playlist, from one round to the next.
    Sequential,
    /// The last one that came out, then those before it.
    Latest,
}
