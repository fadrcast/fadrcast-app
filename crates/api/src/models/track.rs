// SPDX-License-Identifier: AGPL-3.0-only
use fadrcast_engine::Kind;
use laravel::db::Condition;
use laravel::model::model;
use laravel::prelude::*;
use serde::{Deserialize, Serialize};

/// A file of the music folder.
#[model]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "api.ts"))]
pub struct Track {
    pub id: i64,
    #[serde(skip)]
    pub station_id: i64,
    /// Relative to the music folder of the station.
    pub path: String,
    #[default]
    pub category: Category,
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

/// What a file is for, and so where it may go on air.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "api.ts"))]
pub enum Category {
    #[default]
    Music,
    /// Jingles and promos.
    Jingle,
    Podcast,
    Ad,
}

impl Category {
    pub const ALL: [Self; 4] = [Self::Music, Self::Jingle, Self::Podcast, Self::Ad];

    /// Subfolder of the music folder where new files belong to this category.
    pub fn folder(self) -> &'static str {
        match self {
            Self::Music => "music",
            Self::Jingle => "jingles",
            Self::Podcast => "podcasts",
            Self::Ad => "ads",
        }
    }

    /// The category said by the folder of this file, if it says one.
    pub fn of(path: &str) -> Option<Self> {
        let (folder, _) = path.split_once('/')?;
        Self::ALL.into_iter().find(|category| folder.eq_ignore_ascii_case(category.folder()))
    }

    pub fn kind(self) -> Kind {
        match self {
            Self::Music => Kind::Music,
            Self::Jingle => Kind::Jingle,
            Self::Podcast => Kind::Podcast,
            Self::Ad => Kind::Ad,
        }
    }
}
