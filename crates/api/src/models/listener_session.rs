// SPDX-License-Identifier: AGPL-3.0-only
use laravel::model::model;

/// A listening, from connection to disconnection.
#[model]
pub struct ListenerSession {
    pub id: i64,
    pub station_id: i64,
    pub client_id: i64,
    pub connected_at: i64,
    pub disconnected_at: Option<i64>,
    pub last_seen_at: i64,
    #[default]
    pub end_estimated: bool,
    pub ip_hash: Option<String>,
    pub country: Option<String>,
    pub user_agent: Option<String>,
    #[default]
    pub is_bot: bool,
}
