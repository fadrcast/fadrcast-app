// SPDX-License-Identifier: AGPL-3.0-only
use laravel::model::model;
use laravel::time::Timestamp;

/// A change of version of Fadrcast itself.
#[model]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "api.ts"))]
pub struct AppUpdate {
    pub id: i64,
    pub from_version: String,
    pub to_version: String,
    /// Nobody pressed the button.
    pub automatic: bool,
    pub requested_at: i64,
    pub finished_at: Option<i64>,
    #[cfg_attr(test, ts(as = "Option<fadrcast_updater::Outcome>"))]
    pub outcome: Option<String>,
    #[cfg_attr(test, ts(as = "Option<fadrcast_updater::Reason>"))]
    pub reason: Option<String>,
    /// What the programs said.
    pub detail: Option<String>,
    #[serde(skip)]
    pub created_at: Option<Timestamp>,
    #[serde(skip)]
    pub updated_at: Option<Timestamp>,
}

impl AppUpdate {
    /// The one under way, if any.
    pub async fn pending() -> laravel::Result<Option<Self>> {
        Self::query().filter(Self::finished_at.is_null()).order_by(Self::id.desc()).first().await
    }
}
