// SPDX-License-Identifier: AGPL-3.0-only
use super::Category;
use laravel::model::model;
use laravel::time::Timestamp;

#[model]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "api.ts"))]
pub struct Playlist {
    pub id: i64,
    pub station_id: i64,
    pub name: String,
    /// Of every file it holds.
    #[default]
    pub category: Category,
    #[cfg_attr(test, ts(type = "string | null"))]
    pub created_at: Option<Timestamp>,
    #[cfg_attr(test, ts(type = "string | null"))]
    pub updated_at: Option<Timestamp>,
}

#[model]
pub struct PlaylistTrack {
    pub id: i64,
    pub playlist_id: i64,
    pub track_id: i64,
    pub position: i64,
}
