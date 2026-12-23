use laravel::model::model;
use laravel::prelude::*;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};

#[model]
pub struct Playlist {
    pub id: i64,
    pub station_id: i64,
    pub name: String,
    #[default]
    pub mode: PlaylistMode,
    /// Position of the last track chosen, when tracks play in order.
    #[default]
    #[serde(skip)]
    pub cursor: i64,
    pub created_at: Option<Timestamp>,
    pub updated_at: Option<Timestamp>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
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
