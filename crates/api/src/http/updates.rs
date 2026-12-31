// SPDX-License-Identifier: AGPL-3.0-only
//! The version of Fadrcast, and the next ones.

use crate::audience::now;
use crate::changelog::{self, Release};
use crate::mail;
use crate::models::{AppUpdate, Installation};
use crate::updates::{self, Trouble, Updates};
use fadrcast_updater::{Stage, Version};
use laravel::prelude::*;
use laravel::validation::invalid;
use serde::Serialize;

#[derive(Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "api.ts"))]
pub struct Versions {
    installed: &'static str,
    /// Those that came after it, the latest first.
    newer: Vec<Newer>,
    checked_at: Option<i64>,
    trouble: Option<Trouble>,
    /// There is a service to install them from here.
    ready: bool,
    /// Why there is not, when it says so.
    problem: Option<String>,
    auto_update: bool,
    planned: Option<Planned>,
    /// Automatic updates gave up on the next version.
    gave_up: bool,
    under_way: Option<UnderWay>,
    /// The latest first.
    history: Vec<AppUpdate>,
    /// Someone is on air live: an update would cut them.
    live: bool,
    /// How administrators are reached outside of the interface.
    mail: bool,
    webhook: bool,
    timezone: String,
}

#[derive(Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "api.ts"))]
pub struct Newer {
    #[serde(flatten)]
    release: Release,
    /// It is never installed by itself.
    needs_someone: bool,
}

#[derive(Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "api.ts"))]
pub struct Planned {
    version: String,
    at: i64,
}

#[derive(Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "api.ts"))]
pub struct UnderWay {
    version: String,
    /// Nothing before the updater took the order.
    stage: Option<Stage>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct Install {
    #[validate(required, max_length(20))]
    version: String,
    /// What this version asks for was read, and done.
    #[serde(default)]
    confirmed: bool,
}

#[laravel::input]
#[validate(authenticated)]
pub struct Automatic {
    #[validate(required)]
    auto_update: bool,
}

/// What each version changed, up to this one. For everyone.
pub async fn changelog() -> Json<Vec<Release>> {
    Json(changelog::parse(changelog::INSTALLED))
}

pub async fn show(updates: Inject<Updates>) -> laravel::Result<Json<Versions>> {
    updates::settle(now()).await?;
    let current = updates::version();
    let known = updates.known();
    let newer = known.newer.unwrap_or_default();
    let installation = Installation::current().await?;
    let updater = updates::updater();
    let report = updates::report();
    let gave_up = match changelog::by_itself(&newer, current).0 {
        Some(target) => updates::has_failed(&target.version.to_string()).await?,
        None => false,
    };
    Ok(Json(Versions {
        installed: env!("CARGO_PKG_VERSION"),
        newer: newer
            .into_iter()
            .map(|release| Newer { needs_someone: release.needs_someone(current), release })
            .collect(),
        checked_at: known.checked_at,
        trouble: known.trouble,
        ready: updater.is_ok(),
        problem: updater.err().filter(|problem| !problem.is_empty()),
        auto_update: installation.auto_update,
        planned: installation.planned_version.zip(installation.planned_at).map(|(version, at)| Planned { version, at }),
        gave_up,
        under_way: AppUpdate::pending().await?.map(|update| UnderWay {
            stage: report.filter(|report| report.id == update.id).map(|report| report.stage),
            version: update.to_version,
        }),
        history: AppUpdate::query()
            .filter(AppUpdate::finished_at.is_not_null())
            .order_by(AppUpdate::id.desc())
            .limit(10)
            .get()
            .await?
            .into_iter()
            .collect(),
        live: updates::is_live().await?,
        mail: mail::enabled(),
        webhook: updates::webhook().is_some(),
        timezone: updates::clock().await?.map_or_else(|| "UTC".to_owned(), |station| station.timezone),
    }))
}

pub async fn check(updates: Inject<Updates>) -> laravel::Result<Json<Versions>> {
    updates.check().await;
    show(updates).await
}

pub async fn install(updates: Inject<Updates>, Valid(input): Valid<Install>) -> laravel::Result<Json<Versions>> {
    let current = updates::version();
    let newer = updates.known().newer.unwrap_or_default();
    let version = input.version.parse::<Version>().ok();
    let Some(version) = version.filter(|version| newer.iter().any(|release| release.version == *version)) else {
        invalid!(version => "This version does not exist, or is not newer.");
    };
    // Those in between count too.
    let warns = |release: &Release| release.version <= version && release.needs_someone(current);
    if !input.confirmed && newer.iter().any(warns) {
        invalid!(confirmed => "Read what this version asks for first.");
    }
    updates.launch(version, false).await?;
    show(updates).await
}

pub async fn automate(updates: Inject<Updates>, Valid(input): Valid<Automatic>) -> laravel::Result<Json<Versions>> {
    updates::switch(input.auto_update).await?;
    show(updates).await
}

pub async fn postpone(updates: Inject<Updates>) -> laravel::Result<Json<Versions>> {
    updates::postpone().await?;
    show(updates).await
}
