// SPDX-License-Identifier: AGPL-3.0-only
use crate::channels::Channels;
use crate::models::{Category, Clock, ClockStep, Playlist, Station, StepMode};
use laravel::db;
use laravel::http::{Created, NoContent};
use laravel::model::{create, row, update};
use laravel::prelude::*;
use serde::Serialize;

#[laravel::input]
#[validate(authenticated)]
pub struct NewClock {
    #[validate(required, max_length(255), unique(Clock::name, filter = Clock::station_id.eq(route::<Station>())))]
    name: String,
    #[validate(required, between(1, 8))]
    color: i64,
    #[serde(default)]
    #[validate(max_items(100))]
    steps: Vec<StepInput>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct EditClock {
    #[validate(required, max_length(255), unique(Clock::name, ignore = route("clock"), filter = Clock::station_id.eq(route::<Station>())))]
    name: String,
    #[validate(required, between(1, 8))]
    color: i64,
    #[serde(default)]
    #[validate(max_items(100))]
    steps: Vec<StepInput>,
}

#[laravel::input]
pub struct StepInput {
    #[validate(required, exists(Playlist::id, filter = Playlist::station_id.eq(route::<Station>())))]
    playlist_id: i64,
    #[validate(required, between(1, 1440))]
    count: i64,
    #[serde(default)]
    mode: StepMode,
}

#[derive(Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "api.ts"))]
pub struct ClockDetails {
    #[serde(flatten)]
    clock: Clock,
    steps: Vec<Step>,
    /// How long a round lasts, on average.
    duration_ms: i64,
}

#[derive(Serialize, db::FromRow)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "api.ts"))]
pub struct Step {
    #[serde(skip)]
    clock_id: i64,
    playlist_id: i64,
    /// Name of the playlist.
    playlist: String,
    category: Category,
    count: i64,
    mode: StepMode,
    /// Average duration of its tracks. Nothing: the step is skipped, for want of a track that can play.
    average_ms: Option<i64>,
}

/// The clocks of a station, or only this one.
async fn load(station_id: i64, only: Option<i64>) -> laravel::Result<Vec<ClockDetails>> {
    let mut steps = db::query!(
        "SELECT clock_id, playlist_id, playlists.name AS playlist, playlists.category, count, mode,
         (SELECT CAST(AVG(coalesce(points ->> 'end', duration_ms) - coalesce(points ->> 'start', 0)) AS INTEGER)
          FROM tracks JOIN playlist_tracks ON track_id = tracks.id
          WHERE playlist_tracks.playlist_id = clock_steps.playlist_id AND NOT missing AND error IS NULL) AS average_ms
         FROM clock_steps JOIN playlists ON playlists.id = playlist_id
         WHERE station_id = {station_id} ORDER BY clock_id, clock_steps.position"
    )
    .select_as::<Step>()
    .await?;
    let clocks = Clock::query()
        .filter(Clock::station_id.eq(station_id))
        .when_some(only, |query, id| query.filter(Clock::id.eq(id)))
        .order_by(db::raw!("name COLLATE NOCASE"))
        .get()
        .await?;
    let details = |clock: Clock| {
        let steps: Vec<_> = steps.extract_if(.., |step| step.clock_id == clock.id).collect();
        let duration_ms = steps.iter().map(|step| step.count * step.average_ms.unwrap_or(0)).sum();
        ClockDetails { clock, steps, duration_ms }
    };
    Ok(clocks.into_iter().map(details).collect())
}

async fn one(clock: Clock) -> laravel::Result<ClockDetails> {
    load(clock.station_id, Some(clock.id)).await?.pop().ok_or_else(|| laravel::abort(404))
}

pub async fn index(station: Station) -> laravel::Result<Json<Vec<ClockDetails>>> {
    Ok(Json(load(station.id, None).await?))
}

pub async fn show(clock: Clock) -> laravel::Result<Json<ClockDetails>> {
    Ok(Json(one(clock).await?))
}

pub async fn store(station: Station, Valid(input): Valid<NewClock>) -> laravel::Result<Created<ClockDetails>> {
    let clock = db::transaction(async |_| {
        let NewClock { name, color, steps } = &input;
        let clock = create!(Clock { station_id: station.id, name, color: *color }).await?;
        write_steps(clock.id, steps).await?;
        Ok(clock)
    });
    Ok(Created(one(clock.await?).await?))
}

/// Everything at once. The round goes on from the same step.
pub async fn update(
    channels: Inject<Channels>,
    station: Station,
    mut clock: Clock,
    Valid(input): Valid<EditClock>,
) -> laravel::Result<Json<ClockDetails>> {
    db::transaction(async |_| {
        let EditClock { name, color, steps } = &input;
        update!(clock { name, color: *color }).await?;
        ClockStep::query().filter(ClockStep::clock_id.eq(clock.id)).delete().await?;
        write_steps(clock.id, steps).await
    })
    .await?;
    channels.of(&station).refresh();
    Ok(Json(one(clock).await?))
}

async fn write_steps(clock_id: i64, steps: &[StepInput]) -> laravel::Result<()> {
    if steps.is_empty() {
        return Ok(());
    }
    let rows = steps.iter().enumerate().map(|(position, StepInput { playlist_id, count, mode })| {
        let position = position as i64;
        row!(ClockStep { clock_id, playlist_id: *playlist_id, position, count: *count, mode: *mode })
    });
    ClockStep::insert(rows).await?;
    Ok(())
}

/// Its slots go with it.
pub async fn destroy(channels: Inject<Channels>, station: Station, clock: Clock) -> laravel::Result<NoContent> {
    clock.delete().await?;
    channels.of(&station).refresh();
    Ok(NoContent)
}
