// SPDX-License-Identifier: AGPL-3.0-only
//! New versions of Fadrcast: which ones exist, and when to install them.
//!
//! The server only asks. `fadrcast updater`, in a container of its own, replaces the version and puts the previous one
//! back when the new one does not work: see [`fadrcast_updater`].

mod news;
mod night;

use crate::audience::now;
use crate::changelog::{self, Release, after, by_itself};
use crate::channels::Channels;
use crate::config::Radio;
use crate::interruptions::next_cut;
use crate::models::{AppUpdate, Installation, Station};
use crate::radio::current_play;
use fadrcast_updater::{ALIVE, Alive, ORDER, Order, Outcome, REPORT, Reason, Report, SILENCE, Version};
use laravel::config::Section;
use laravel::db;
use laravel::http::client;
use laravel::model::{create, update};
use laravel::prelude::*;
use news::{News, tell};
use serde::Serialize;
use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard};

pub use news::webhook;

const HOUR: i64 = 3600;
const CHECK_EVERY: i64 = 6 * HOUR;
/// Administrators have at least this long to say no.
const NOTICE: i64 = 12 * HOUR;
/// Nothing that starts on time in the next minutes: the station may take one or two to come back.
const ROOM: i64 = 300;
/// The updater takes an order within seconds.
const TAKEN_WITHIN: i64 = 120;
/// Longer than everything it does, one after the other.
const LONGEST: i64 = 2 * HOUR;

#[derive(Clone, Section)]
pub struct Publishing {
    /// Changelog of the latest version. Empty: never look for one.
    #[env("UPDATE_FEED", default = "https://github.com/fadrcast/fadrcast-app/releases/latest/download/CHANGELOG.md")]
    pub feed: String,
    /// Folder where the updater says what it does.
    #[env("UPDATER_PATH", default = "/updater")]
    pub updater: PathBuf,
}

/// Why nothing is known about the new versions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "api.ts"))]
pub enum Trouble {
    /// This server is told not to look.
    Off,
    NotPublished,
    Unreachable,
}

#[derive(Default, Clone)]
pub struct Known {
    /// The versions after this one, the latest first. `None` before the first answer.
    pub newer: Option<Vec<Release>>,
    pub checked_at: Option<i64>,
    pub trouble: Option<Trouble>,
}

#[derive(Default)]
pub struct Updates {
    known: Mutex<Known>,
    /// Two updates never start together.
    starting: tokio::sync::Mutex<()>,
}

pub fn version() -> Version {
    env!("CARGO_PKG_VERSION").parse().expect("Cargo knows what a version is")
}

impl Updates {
    pub fn known(&self) -> Known {
        self.lock().clone()
    }

    fn lock(&self) -> MutexGuard<'_, Known> {
        self.known.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Ask which versions exist.
    pub async fn check(&self) {
        let feed = laravel::config().section::<Publishing>().feed.trim().to_owned();
        let found = if feed.is_empty() { Err(Trouble::Off) } else { read(&feed).await };
        let mut known = self.lock();
        known.checked_at = Some(now());
        known.trouble = found.as_ref().err().copied();
        if let Ok(releases) = found {
            known.newer = Some(after(&releases, version()));
        }
    }

    /// Ask for this version. The answer comes with [`settle`], maybe from the next one.
    pub async fn launch(&self, to: Version, automatic: bool) -> laravel::Result<AppUpdate> {
        let _alone = self.starting.lock().await;
        if AppUpdate::pending().await?.is_some() {
            return Err(laravel::abort_with(409, "An update is already under way."));
        }
        if let Err(problem) = updater() {
            tracing::warn!(problem, "no update");
            return Err(laravel::abort_with(409, "The update service does not run."));
        }
        let from = version();
        let order = order_file();
        if let Some(folder) = order.parent() {
            std::fs::create_dir_all(folder)?;
        }
        let update = create!(AppUpdate {
            from_version: from.to_string(),
            to_version: to.to_string(),
            automatic,
            requested_at: now(),
        })
        .await?;
        if let Err(error) = fadrcast_updater::write(&order, &Order { id: update.id, from, to }) {
            update.delete().await?;
            return Err(error.into());
        }
        plan(None).await?;
        Ok(update)
    }
}

async fn read(feed: &str) -> Result<Vec<Release>, Trouble> {
    let answer = client::get(feed).timeout(15.seconds()).await.map_err(|error| {
        tracing::warn!(%error, "cannot look for a new version");
        Trouble::Unreachable
    })?;
    if answer.status() == 404 {
        return Err(Trouble::NotPublished);
    }
    let releases = if answer.successful() { changelog::parse(&answer.text()) } else { Vec::new() };
    if releases.is_empty() { Err(Trouble::Unreachable) } else { Ok(releases) }
}

fn order_file() -> PathBuf {
    let config = laravel::config();
    config.section::<Radio>().data(&config.app).join(ORDER)
}

fn told<T: serde::de::DeserializeOwned>(name: &str) -> Option<T> {
    fadrcast_updater::read(&laravel::config().section::<Publishing>().updater.join(name))
}

pub fn report() -> Option<Report> {
    told(REPORT)
}

/// Whether there is someone to update this server, or why not.
pub fn updater() -> Result<(), String> {
    match told::<Alive>(ALIVE).filter(|alive| now() - alive.at < SILENCE) {
        Some(Alive { problem: None, .. }) => Ok(()),
        Some(Alive { problem: Some(problem), .. }) => Err(problem),
        None => Err(String::new()),
    }
}

/// Called every few seconds.
pub async fn follow(updates: Inject<Updates>, channels: Inject<Channels>) -> laravel::Result<()> {
    let now = now();
    settle(now).await?;
    let known = updates.known();
    let wait = if known.trouble == Some(Trouble::Unreachable) { HOUR } else { CHECK_EVERY };
    if known.checked_at.is_none_or(|checked| now - checked >= wait) {
        updates.check().await;
    }
    automate(&updates, &channels, now).await
}

/// Note how the update ended, as soon as the updater says it.
pub async fn settle(now: i64) -> laravel::Result<()> {
    let Some(update) = AppUpdate::pending().await? else { return Ok(()) };
    let report = report().filter(|report| report.id == update.id);
    let late = now - update.requested_at;
    let (outcome, reason, detail) = match report {
        Some(Report { outcome: Some(outcome), reason, detail, .. }) => (outcome, reason, detail),
        None if late > TAKEN_WITHIN => (Outcome::Failed, Some(Reason::NoUpdater), None),
        _ if late > LONGEST => (Outcome::Failed, Some(Reason::Interrupted), None),
        _ => return Ok(()),
    };
    let _ = std::fs::remove_file(order_file());
    let (id, outcome, reason) = (update.id, outcome.name(), reason.map(Reason::name));
    // Someone may be looking at the page at the same time: it is told once.
    let changed = db::query!(
        "UPDATE app_updates SET finished_at = {now}, outcome = {outcome}, reason = {reason}, detail = {detail}
         WHERE id = {id} AND finished_at IS NULL"
    )
    .update()
    .await?;
    let update = AppUpdate::find_or_fail(id).await?;
    // Whoever pressed the button is in front of the result, when it is a good one.
    if changed == 1
        && (update.automatic || outcome != Outcome::Done.name())
        && let Some(station) = clock().await?
    {
        tell(News::Over(&update), &station).await?;
    }
    Ok(())
}

/// The station whose nights are those of the server.
pub async fn clock() -> laravel::Result<Option<Station>> {
    Station::query().order_by(Station::id.asc()).first().await
}

async fn plan(planned: Option<(&str, i64)>) -> laravel::Result<()> {
    let mut installation = Installation::current().await?;
    let planned_version = planned.map(|(version, _)| version.to_owned());
    let planned_at = planned.map(|(_, at)| at);
    update!(installation { planned_version, planned_at }).await?;
    Ok(())
}

pub async fn switch(auto_update: bool) -> laravel::Result<()> {
    let mut installation = Installation::current().await?;
    // Off then on again: told again.
    let (planned_version, planned_at, told_version) = (None::<String>, None::<i64>, None::<String>);
    update!(installation { auto_update, planned_version, planned_at, told_version }).await?;
    Ok(())
}

/// Not that night: the next one.
pub async fn postpone() -> laravel::Result<()> {
    let Installation { planned_version: Some(version), planned_at: Some(at), .. } = Installation::current().await?
    else {
        return Ok(());
    };
    let Some(station) = clock().await? else { return Ok(()) };
    let load = night::load(&station, now()).await?;
    plan(Some((&version, night::quietest(&station, &load, at.max(now()) + NOTICE)))).await
}

async fn automate(updates: &Updates, channels: &Channels, now: i64) -> laravel::Result<()> {
    let installation = Installation::current().await?;
    let Some(newer) = updates.known().newer else { return Ok(()) };
    if !installation.auto_update || updater().is_err() || AppUpdate::pending().await?.is_some() {
        return Ok(());
    }
    let Some(station) = clock().await? else { return Ok(()) };
    let (target, blocked) = by_itself(&newer, version());

    if let (Some(planned), Some(at)) = (&installation.planned_version, installation.planned_at) {
        // Installed by hand since, or taken back by those who publish.
        let release = newer.iter().find(|release| release.version.to_string() == *planned);
        let Some(release) = release.filter(|release| target.is_some_and(|target| release.version <= target.version))
        else {
            return plan(None).await;
        };
        if now < at {
            return Ok(());
        }
        if now < night::end(&station, at) {
            if is_calm(channels, now).await? {
                updates.launch(release.version, true).await?;
            }
            return Ok(());
        }
        let load = night::load(&station, now).await?;
        let at = night::quietest(&station, &load, now + HOUR);
        plan(Some((planned, at))).await?;
        return tell(News::Postponed { version: planned, at }, &station).await;
    }

    if let Some(release) = target {
        let version = release.version.to_string();
        if has_failed(&version).await? {
            return Ok(());
        }
        let load = night::load(&station, now).await?;
        let at = night::quietest(&station, &load, now + NOTICE);
        plan(Some((&version, at))).await?;
        return tell(News::Planned { release, at }, &station).await;
    }
    if let Some(release) = blocked
        && installation.told_version != Some(release.version.to_string())
    {
        let mut installation = installation;
        update!(installation { told_version: Some(release.version.to_string()) }).await?;
        return tell(News::Blocked { release }, &station).await;
    }
    Ok(())
}

/// A version that did not work is not tried again without someone. One that could not be tried has three chances.
pub async fn has_failed(version: &str) -> laravel::Result<bool> {
    let failures = AppUpdate::query().filter(AppUpdate::to_version.eq(version) & AppUpdate::outcome.ne("done"));
    let failures = failures.get().await?;
    Ok(failures.len() >= 3 || failures.iter().any(|update| update.outcome.as_deref() != Some("failed")))
}

/// Someone is speaking on one of the stations.
pub async fn is_live() -> laravel::Result<bool> {
    for station in Station::query().filter(Station::on_air.eq(true)).get().await? {
        if current_play(station.id).await?.is_some_and(|play| play.kind == "live") {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Every station plays music, and nothing starts on time soon.
async fn is_calm(channels: &Channels, now: i64) -> laravel::Result<bool> {
    for station in Station::query().filter(Station::on_air.eq(true)).get().await? {
        // Its trouble would be taken for one of the new version, or the other way round.
        if crate::guard::Trouble::of(&station, &channels.of(&station).status()).is_some() {
            return Ok(false);
        }
        let on_air = current_play(station.id).await?;
        if on_air.is_some_and(|play| play.kind == "live" || play.interruption.is_some())
            || next_cut(&station, now, ROOM).await?.is_some()
        {
            return Ok(false);
        }
    }
    Ok(true)
}

#[cfg(test)]
mod tests;
