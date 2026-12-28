// SPDX-License-Identifier: AGPL-3.0-only
use crate::audience::now;
use crate::channels::Channels;
use crate::interruptions::{Outlook, Source, next_at, outlook};
use crate::models::{Interruption, MissedInterruption, Playlist, Station, StepMode, Track};
use fadrcast_schedule::Recurrence;
use laravel::db;
use laravel::http::{Created, NoContent};
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::validation::invalid;
use serde::Serialize;
use std::collections::HashMap;

fn yes() -> bool {
    true
}

fn one() -> i64 {
    1
}

#[laravel::input(fills = Interruption)]
#[validate(authenticated)]
pub struct NewInterruption {
    #[validate(required, max_length(255), unique(Interruption::name, filter = Interruption::station_id.eq(route::<Station>())))]
    name: String,
    #[serde(default = "yes")]
    active: bool,
    /// Whether the schedule of the public API shows it.
    #[serde(default = "yes")]
    public: bool,
    /// From 0 (Monday) to 6 (Sunday).
    #[validate(required, max_items(7))]
    days: Vec<u8>,
    /// Minutes since midnight.
    #[validate(required, between(0, 1439))]
    starts_at: i64,
    #[validate(between(1, 1440))]
    every: Option<i64>,
    #[validate(between(0, 1439))]
    until: Option<i64>,
    #[serde(default = "yes")]
    on_time: bool,
    #[validate(exists(Track::id, filter = Track::station_id.eq(route::<Station>())))]
    track_id: Option<i64>,
    #[validate(exists(Playlist::id, filter = Playlist::station_id.eq(route::<Station>())))]
    playlist_id: Option<i64>,
    /// The ads of the moment, instead of a file or a playlist.
    #[serde(default)]
    ads: bool,
    #[validate(between(10, 3600))]
    max_seconds: Option<i64>,
    #[serde(default = "one")]
    #[validate(between(1, 100))]
    count: i64,
    #[serde(default)]
    mode: StepMode,
    #[validate(exists(Track::id, filter = Track::station_id.eq(route::<Station>())))]
    intro_id: Option<i64>,
    #[validate(exists(Track::id, filter = Track::station_id.eq(route::<Station>())))]
    outro_id: Option<i64>,
    /// Music under the voices.
    #[validate(exists(Track::id, filter = Track::station_id.eq(route::<Station>())))]
    bed_id: Option<i64>,
    /// How far under them, in decibels. As the station does when it is not given.
    #[fill(skip)]
    #[validate(between(6, 40))]
    bed_below: Option<i64>,
    /// Whether it also plays under the intro and the outro.
    #[serde(default)]
    bed_around: bool,
    /// Seconds it is heard alone, before the first thing it plays under.
    #[serde(default)]
    #[validate(between(0.0, 30.0))]
    bed_ahead: f64,
}

#[laravel::input(fills = Interruption)]
#[validate(authenticated)]
pub struct EditInterruption {
    #[validate(required, max_length(255), unique(Interruption::name, ignore = route("interruption"), filter = Interruption::station_id.eq(route::<Station>())))]
    name: String,
    #[serde(default = "yes")]
    active: bool,
    /// Whether the schedule of the public API shows it.
    #[serde(default = "yes")]
    public: bool,
    #[validate(required, max_items(7))]
    days: Vec<u8>,
    #[validate(required, between(0, 1439))]
    starts_at: i64,
    #[validate(between(1, 1440))]
    every: Option<i64>,
    #[validate(between(0, 1439))]
    until: Option<i64>,
    #[serde(default = "yes")]
    on_time: bool,
    #[validate(exists(Track::id, filter = Track::station_id.eq(route::<Station>())))]
    track_id: Option<i64>,
    #[validate(exists(Playlist::id, filter = Playlist::station_id.eq(route::<Station>())))]
    playlist_id: Option<i64>,
    /// The ads of the moment, instead of a file or a playlist.
    #[serde(default)]
    ads: bool,
    #[validate(between(10, 3600))]
    max_seconds: Option<i64>,
    #[serde(default = "one")]
    #[validate(between(1, 100))]
    count: i64,
    #[serde(default)]
    mode: StepMode,
    #[validate(exists(Track::id, filter = Track::station_id.eq(route::<Station>())))]
    intro_id: Option<i64>,
    #[validate(exists(Track::id, filter = Track::station_id.eq(route::<Station>())))]
    outro_id: Option<i64>,
    /// Music under the voices.
    #[validate(exists(Track::id, filter = Track::station_id.eq(route::<Station>())))]
    bed_id: Option<i64>,
    /// How far under them, in decibels. As the station does when it is not given.
    #[fill(skip)]
    #[validate(between(6, 40))]
    bed_below: Option<i64>,
    /// Whether it also plays under the intro and the outro.
    #[serde(default)]
    bed_around: bool,
    /// Seconds it is heard alone, before the first thing it plays under.
    #[serde(default)]
    #[validate(between(0.0, 30.0))]
    bed_ahead: f64,
}

/// What decides when it finds something to play.
#[laravel::input]
#[validate(authenticated)]
pub struct Draft {
    #[validate(required, max_items(7))]
    days: Vec<u8>,
    #[validate(required, between(0, 1439))]
    starts_at: i64,
    #[validate(between(1, 1440))]
    every: Option<i64>,
    #[validate(between(0, 1439))]
    until: Option<i64>,
    #[validate(exists(Track::id, filter = Track::station_id.eq(route::<Station>())))]
    track_id: Option<i64>,
    #[validate(exists(Playlist::id, filter = Playlist::station_id.eq(route::<Station>())))]
    playlist_id: Option<i64>,
    /// The ads of the moment, instead of a file or a playlist.
    #[serde(default)]
    ads: bool,
    #[validate(between(10, 3600))]
    max_seconds: Option<i64>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct Order {
    #[validate(required)]
    ids: Vec<i64>,
}

#[derive(Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "api.ts"))]
pub struct InterruptionDetails {
    #[serde(flatten)]
    interruption: Interruption,
    /// Name of its file or of its playlist. Nothing: it was deleted, or it plays the ads of the moment.
    source: Option<String>,
    intro: Option<String>,
    outro: Option<String>,
    bed: Option<String>,
    /// Unix time, unless it is paused.
    next_at: Option<i64>,
    outlook: Outlook,
}

async fn details(station: &Station, all: Vec<Interruption>) -> laravel::Result<Vec<InterruptionDetails>> {
    let ids = all
        .iter()
        .flat_map(|each| [each.track_id, each.intro_id, each.outro_id, each.bed_id])
        .flatten()
        .collect::<Vec<_>>();
    let tracks = Track::query().filter(Track::id.is_in(ids)).get().await?;
    let titles: HashMap<_, _> = tracks.into_iter().map(|track| (track.id, track.title)).collect();
    let ids = all.iter().filter_map(|each| each.playlist_id).collect::<Vec<_>>();
    let playlists = Playlist::query().filter(Playlist::id.is_in(ids)).get().await?;
    let playlists: HashMap<_, _> = playlists.into_iter().map(|playlist| (playlist.id, playlist.name)).collect();
    let title = |id: Option<i64>| id.and_then(|id| titles.get(&id).cloned());
    let mut answer = Vec::new();
    for interruption in all {
        let Interruption { track_id, playlist_id, .. } = interruption;
        answer.push(InterruptionDetails {
            source: title(track_id).or_else(|| playlist_id.and_then(|id| playlists.get(&id).cloned())),
            intro: title(interruption.intro_id),
            outro: title(interruption.outro_id),
            bed: title(interruption.bed_id),
            next_at: next_at(&interruption, station, now()),
            outlook: outlook(station, &interruption.times(), &Source::of(&interruption)).await?,
            interruption,
        });
    }
    Ok(answer)
}

async fn alone(station: &Station, interruption: Interruption) -> laravel::Result<InterruptionDetails> {
    details(station, vec![interruption]).await?.pop().ok_or_else(|| laravel::abort(404))
}

/// In the order they follow each other at the same time.
pub async fn index(station: Station) -> laravel::Result<Json<Vec<InterruptionDetails>>> {
    let all = Interruption::query()
        .filter(Interruption::station_id.eq(station.id))
        .order_by(Interruption::position.asc())
        .order_by(Interruption::id.asc())
        .get()
        .await?;
    Ok(Json(details(&station, all).await?))
}

pub async fn show(station: Station, interruption: Interruption) -> laravel::Result<Json<InterruptionDetails>> {
    Ok(Json(alone(&station, interruption).await?))
}

pub async fn store(
    channels: Inject<Channels>,
    station: Station,
    Valid(input): Valid<NewInterruption>,
) -> laravel::Result<Created<InterruptionDetails>> {
    let times = times(&input.days, input.starts_at, input.every, input.until)?;
    check(&times, input.track_id, input.playlist_id, input.ads, input.max_seconds)?;
    let max_seconds = input.max_seconds.filter(|_| input.ads);
    let id = station.id;
    let position = db::query!("SELECT coalesce(max(position) + 1, 0) FROM interruptions WHERE station_id = {id}")
        .scalar::<i64>()
        .await?
        .unwrap_or(0);
    let bed_below = input.bed_below.unwrap_or(station.bed_below);
    let interruption =
        create!(Interruption { station_id: id, position, done_at: now(), max_seconds, bed_below, ..input }).await?;
    // What follows was chosen for the time there was.
    channels.of(&station).refresh();
    Ok(Created(alone(&station, interruption).await?))
}

/// What was due before the change does not happen.
pub async fn update(
    channels: Inject<Channels>,
    station: Station,
    mut interruption: Interruption,
    Valid(input): Valid<EditInterruption>,
) -> laravel::Result<Json<InterruptionDetails>> {
    let times = times(&input.days, input.starts_at, input.every, input.until)?;
    check(&times, input.track_id, input.playlist_id, input.ads, input.max_seconds)?;
    let max_seconds = input.max_seconds.filter(|_| input.ads);
    // Another playlist starts from its beginning.
    let cursor = interruption.cursor.filter(|_| interruption.playlist_id == input.playlist_id);
    let done_at = interruption.done_at.max(now());
    let bed_below = input.bed_below.unwrap_or(station.bed_below);
    update!(interruption { cursor, done_at, max_seconds, bed_below, ..input }).await?;
    channels.of(&station).refresh();
    Ok(Json(alone(&station, interruption).await?))
}

pub async fn destroy(
    channels: Inject<Channels>,
    station: Station,
    interruption: Interruption,
) -> laravel::Result<NoContent> {
    interruption.delete().await?;
    channels.of(&station).refresh();
    Ok(NoContent)
}

/// What the seven days to come look like, before saving.
pub async fn preview(station: Station, Valid(input): Valid<Draft>) -> laravel::Result<Json<Outlook>> {
    let times = times(&input.days, input.starts_at, input.every, input.until)?;
    let Draft { track_id, playlist_id, ads, max_seconds, .. } = input;
    check(&times, track_id, playlist_id, ads, max_seconds)?;
    let source = match max_seconds {
        Some(max_seconds) if ads => Source::Ads { max_seconds },
        _ => Source::Files { track_id, playlist_id },
    };
    Ok(Json(outlook(&station, &times, &source).await?))
}

pub async fn order(station: Station, Valid(input): Valid<Order>) -> laravel::Result<NoContent> {
    let station_id = station.id;
    db::transaction(async |_| {
        for (position, id) in input.ids.iter().enumerate() {
            let position = position as i64;
            db::query!("UPDATE interruptions SET position = {position} WHERE id = {id} AND station_id = {station_id}")
                .update()
                .await?;
        }
        Ok(())
    })
    .await?;
    Ok(NoContent)
}

/// The last ones that did not play.
pub async fn missed(station: Station) -> laravel::Result<Json<Vec<MissedInterruption>>> {
    let missed = MissedInterruption::query()
        .filter(MissedInterruption::station_id.eq(station.id))
        .order_by(MissedInterruption::due_at.desc())
        .order_by(MissedInterruption::id.desc())
        .limit(50)
        .get()
        .await?;
    Ok(Json(missed))
}

fn times(days: &[u8], starts_at: i64, every: Option<i64>, until: Option<i64>) -> laravel::Result<Recurrence> {
    if every.is_some() != until.is_some() {
        invalid!(until => "A repetition needs both an interval and a last time.");
    }
    let repeat = every.zip(until).map(|(every, until)| (every as u32, until as u32));
    Ok(Recurrence { days: days.to_vec(), starts_at: starts_at as u32, repeat })
}

fn check(
    times: &Recurrence,
    track_id: Option<i64>,
    playlist_id: Option<i64>,
    ads: bool,
    max_seconds: Option<i64>,
) -> laravel::Result<()> {
    if !times.is_valid() {
        invalid!(days => "Each day is a number from 0 (Monday) to 6 (Sunday), and comes once.");
    }
    if [track_id.is_some(), playlist_id.is_some(), ads].into_iter().filter(|chosen| *chosen).count() != 1 {
        invalid!(track_id => "Choose a file, a playlist or the ads of the moment.");
    }
    if ads && max_seconds.is_none() {
        invalid!(max_seconds => "Say how long the ads may last.");
    }
    Ok(())
}
