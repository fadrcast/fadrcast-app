// SPDX-License-Identifier: AGPL-3.0-only
use laravel::model::model;
use laravel::prelude::*;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};

/// What an AI assistant shows to get into one station.
#[model]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "api.ts"))]
pub struct ApiKey {
    pub id: i64,
    #[serde(skip)]
    pub station_id: i64,
    #[serde(skip)]
    pub user_id: i64,
    pub name: String,
    /// Hash of the key: the key itself is shown once.
    #[serde(skip)]
    pub token: String,
    pub access: Access,
    pub last_used_at: Option<i64>,
    #[cfg_attr(test, ts(type = "string | null"))]
    pub created_at: Option<Timestamp>,
    #[serde(skip)]
    pub updated_at: Option<Timestamp>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "api.ts"))]
pub enum Access {
    #[default]
    Read,
    /// The library and the program. Nothing is deleted, and nothing goes on or off air.
    Edit,
}
