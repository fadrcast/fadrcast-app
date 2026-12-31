// SPDX-License-Identifier: AGPL-3.0-only
use laravel::model::{create, model};
use laravel::prelude::*;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};

/// What is decided for the whole server. There is a single one.
#[model]
pub struct Installation {
    pub id: i64,
    pub registration: Registration,
    /// New versions of Fadrcast install themselves at night.
    #[default]
    pub auto_update: bool,
    /// The one the administrators were told about, and when.
    pub planned_version: Option<String>,
    pub planned_at: Option<i64>,
    /// The last version they were told to install themselves.
    pub told_version: Option<String>,
    #[serde(skip)]
    pub created_at: Option<Timestamp>,
    #[serde(skip)]
    pub updated_at: Option<Timestamp>,
}

/// Who may create an account, besides the administrators of the server.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "api.ts"))]
pub enum Registration {
    /// Nobody: a personal server is not a place for strangers.
    Closed,
    /// Those who receive an invitation to a team.
    Invitation,
    /// Anyone who can read the e-mails sent to their address.
    Open,
}

impl Installation {
    pub async fn current() -> laravel::Result<Self> {
        match Self::query().first().await? {
            Some(installation) => Ok(installation),
            None => create!(Self { registration: Registration::Closed }).await,
        }
    }
}

/// A link sent to an address, which proves that whoever follows it reads its e-mails.
#[model]
pub struct EmailLink {
    pub id: i64,
    pub purpose: Purpose,
    pub email: String,
    /// Hash of the secret part of the link.
    #[serde(skip)]
    pub token: String,
    pub expires_at: i64,
    #[serde(skip)]
    pub created_at: Option<Timestamp>,
    #[serde(skip)]
    pub updated_at: Option<Timestamp>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "api.ts"))]
pub enum Purpose {
    /// Create an account.
    Account,
    /// Choose a new password.
    Password,
}
