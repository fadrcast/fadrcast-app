// SPDX-License-Identifier: AGPL-3.0-only
use laravel::auth::{Authenticatable, RememberToken};
use laravel::hash::PasswordHash;
use laravel::model::model;
use laravel::time::Timestamp;

/// Someone who signs in to the interface.
#[model]
#[derive(Authenticatable)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "api.ts"))]
pub struct User {
    pub id: i64,
    pub name: String,
    pub email: String,
    #[serde(skip)]
    pub password: PasswordHash,
    /// Manages the accounts of the server. The teams say who does what in a station.
    #[default]
    pub is_admin: bool,
    #[serde(skip)]
    pub remember_token: Option<RememberToken>,
    #[cfg_attr(test, ts(type = "string | null"))]
    pub created_at: Option<Timestamp>,
    #[cfg_attr(test, ts(type = "string | null"))]
    pub updated_at: Option<Timestamp>,
}
