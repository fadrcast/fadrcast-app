// SPDX-License-Identifier: AGPL-3.0-only
use super::Category;
use laravel::model::model;
use laravel::prelude::*;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};

#[model]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "api.ts"))]
pub struct Playlist {
    pub id: i64,
    pub station_id: i64,
    pub name: String,
    /// Of every file it holds.
    #[default]
    pub category: Category,
    #[default]
    pub mode: PlaylistMode,
    /// Position of the last track chosen, when tracks play in order.
    #[default]
    #[serde(skip)]
    pub cursor: i64,
    #[cfg_attr(test, ts(type = "string | null"))]
    pub created_at: Option<Timestamp>,
    #[cfg_attr(test, ts(type = "string | null"))]
    pub updated_at: Option<Timestamp>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "api.ts"))]
pub enum PlaylistMode {
    Shuffle,
    Sequential,
}

#[model]
pub struct PlaylistTrack {
    pub id: i64,
    pub playlist_id: i64,
    pub track_id: i64,
    pub position: i64,
}
