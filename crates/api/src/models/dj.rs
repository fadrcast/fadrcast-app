// SPDX-License-Identifier: AGPL-3.0-only
use laravel::hash::PasswordHash;
use laravel::model::model;
use laravel::time::Timestamp;

/// Someone who may take the air live.
#[model]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "api.ts"))]
pub struct Dj {
    pub id: i64,
    pub station_id: i64,
    pub name: String,
    pub username: String,
    #[serde(skip)]
    pub password: PasswordHash,
    #[default]
    pub enabled: bool,
    pub last_live_at: Option<i64>,
    #[cfg_attr(test, ts(type = "string | null"))]
    pub created_at: Option<Timestamp>,
    #[cfg_attr(test, ts(type = "string | null"))]
    pub updated_at: Option<Timestamp>,
}
