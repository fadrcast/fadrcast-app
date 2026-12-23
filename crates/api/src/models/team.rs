// SPDX-License-Identifier: AGPL-3.0-only
use crate::models::{Station, User};
use laravel::model::{BelongsTo, HasMany, model};
use laravel::prelude::*;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};

/// People who run stations together.
#[model]
pub struct Team {
    pub id: i64,
    pub name: String,
    #[serde(skip)]
    pub created_at: Option<Timestamp>,
    #[serde(skip)]
    pub updated_at: Option<Timestamp>,
    #[has_many]
    pub members: HasMany<Member>,
    #[has_many]
    pub invitations: HasMany<Invitation>,
    #[has_many]
    pub stations: HasMany<Station>,
}

/// Someone in a team.
#[model]
pub struct Member {
    pub id: i64,
    pub team_id: i64,
    pub user_id: i64,
    pub role: Role,
    #[serde(skip)]
    pub created_at: Option<Timestamp>,
    #[serde(skip)]
    pub updated_at: Option<Timestamp>,
    #[belongs_to]
    pub user: BelongsTo<User>,
}

impl Member {
    pub async fn of(team_id: i64, user_id: i64) -> laravel::Result<Option<Self>> {
        Self::query().filter(Self::team_id.eq(team_id) & Self::user_id.eq(user_id)).first().await
    }
}

/// From the most powerful to the least.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "api.ts"))]
pub enum Role {
    /// Everything, up to deleting the team.
    Owner,
    /// Stations, settings, people, going on air.
    Admin,
    /// The program: library, playlists, clocks, schedule, and statistics.
    Editor,
}

impl Role {
    /// Whether this role can do what the other one can.
    pub fn includes(self, other: Self) -> bool {
        self as u8 <= other as u8
    }
}

/// A link that lets someone into a team, once.
#[model]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "api.ts"))]
pub struct Invitation {
    pub id: i64,
    #[serde(skip)]
    pub team_id: i64,
    pub role: Role,
    /// Hash of the secret part of the link.
    #[serde(skip)]
    pub token: String,
    pub email: Option<String>,
    pub expires_at: i64,
    #[serde(skip)]
    pub created_at: Option<Timestamp>,
    #[serde(skip)]
    pub updated_at: Option<Timestamp>,
}
