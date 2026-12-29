// SPDX-License-Identifier: AGPL-3.0-only
use crate::fetch::Version;
use laravel::model::model;
use laravel::time::Timestamp;

/// A podcast whose episodes come into the library by themselves.
#[model]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "api.ts"))]
pub struct Podcast {
    pub id: i64,
    #[serde(skip)]
    pub station_id: i64,
    /// Where its episodes go. Nothing once someone deleted it.
    pub playlist_id: Option<i64>,
    /// Address of its feed.
    pub url: String,
    pub title: String,
    #[serde(skip)]
    pub image: Option<String>,
    /// Name of its image.
    pub cover: Option<String>,
    /// How many episodes stay. Nothing: all of them.
    pub keep: Option<i64>,
    /// Days an episode may go on air once it is out. Nothing: always.
    pub days: Option<i64>,
    #[serde(skip)]
    pub etag: Option<String>,
    #[serde(skip)]
    pub last_modified: Option<String>,
    /// Unix time.
    pub checked_at: Option<i64>,
    /// Why the feed could not be read the last time.
    pub error: Option<String>,
    #[cfg_attr(test, ts(type = "string | null"))]
    pub created_at: Option<Timestamp>,
    #[serde(skip)]
    pub updated_at: Option<Timestamp>,
}

impl Podcast {
    pub fn version(&self) -> Version {
        Version { etag: self.etag.clone(), last_modified: self.last_modified.clone() }
    }
}

#[model]
pub struct PodcastEpisode {
    pub id: i64,
    pub podcast_id: i64,
    /// Nothing before its file arrives, and once someone deleted it.
    pub track_id: Option<i64>,
    pub guid: String,
    pub url: String,
    pub title: String,
    /// Unix time.
    pub published_at: i64,
    /// Where its file was put.
    pub path: Option<String>,
    pub error: Option<String>,
}
