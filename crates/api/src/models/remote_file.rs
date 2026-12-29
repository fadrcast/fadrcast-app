// SPDX-License-Identifier: AGPL-3.0-only
use crate::fetch::Version;
use fadrcast_schedule::Period;
use laravel::db::Json;
use laravel::model::model;
use laravel::time::Timestamp;

/// A file of the library that comes from an address, and may follow what changes there.
#[model]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "api.ts"))]
pub struct RemoteFile {
    pub id: i64,
    #[serde(skip)]
    pub station_id: i64,
    /// Nothing before it arrives.
    pub track_id: Option<i64>,
    pub url: String,
    /// What to call it, when someone said so.
    pub title: Option<String>,
    #[default]
    #[serde(skip)]
    pub periods: Json<Vec<Period>>,
    /// Minutes between two looks at the address. Nothing: it was read once.
    pub every: Option<i64>,
    #[serde(skip)]
    pub path: Option<String>,
    #[serde(skip)]
    pub etag: Option<String>,
    #[serde(skip)]
    pub last_modified: Option<String>,
    /// Unix time.
    pub checked_at: Option<i64>,
    /// When the file last changed there.
    pub changed_at: Option<i64>,
    /// Why it could not be read the last time.
    pub error: Option<String>,
    #[serde(skip)]
    pub created_at: Option<Timestamp>,
    #[serde(skip)]
    pub updated_at: Option<Timestamp>,
}

impl RemoteFile {
    pub fn version(&self) -> Version {
        Version { etag: self.etag.clone(), last_modified: self.last_modified.clone() }
    }
}
