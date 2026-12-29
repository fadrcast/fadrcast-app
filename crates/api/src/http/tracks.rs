// SPDX-License-Identifier: AGPL-3.0-only
use super::library;
use crate::channels::Channels;
use crate::models::{Category, Station, Track};
use fadrcast_schedule::{Hours, Period};
use laravel::db;
use laravel::http::NoContent;
use laravel::model::update;
use laravel::pagination::Paginator;
use laravel::prelude::*;
use laravel::time::civil::Date;
use laravel::validation::{Sometimes, invalid};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum State {
    /// Can go on air.
    Playable,
    Missing,
    Error,
    /// Ads and podcasts, by the dates of their periods.
    Upcoming,
    Current,
    Over,
}

#[derive(Clone, Copy, Default, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum Sort {
    /// Tracks without an artist come last.
    #[default]
    Artist,
    Title,
    Duration,
    Added,
}

#[laravel::query]
pub struct Filters {
    /// In the title, the artist, the album or the name of the file.
    #[validate(max_length(100))]
    search: Option<String>,
    state: Option<State>,
    category: Option<Category>,
    /// Leave out the tracks of this playlist.
    outside: Option<i64>,
    #[default]
    sort: Sort,
    #[default]
    descending: bool,
    #[default = 50]
    #[validate(between(1, 200))]
    per_page: u64,
}

#[laravel::input(fills = Track)]
#[validate(authenticated)]
pub struct Texts {
    #[validate(required, max_length(255))]
    title: Sometimes<String>,
    #[validate(max_length(255))]
    artist: Sometimes<Option<String>>,
    #[validate(max_length(255))]
    album: Sometimes<Option<String>>,
    #[validate(max_length(255))]
    genre: Sometimes<Option<String>>,
}

pub async fn index(station: Station, Query(filters): Query<Filters>) -> laravel::Result<Json<Paginator<Track>>> {
    let today = station.today();
    let tracks = Track::query()
        .filter(Track::station_id.eq(station.id))
        .when_some(filters.search, |query, text| {
            query.filter(
                Track::title.contains(&text)
                    | Track::artist.contains(&text)
                    | Track::album.contains(&text)
                    | Track::path.contains(&text),
            )
        })
        .when_some(filters.state, |query, state| match state {
            State::Playable => query.filter(Track::is_playable()),
            State::Missing => query.filter(Track::missing.eq(true)),
            State::Error => query.filter(Track::error.is_not_null()),
            State::Current => query.filter(Track::is_current(today)),
            State::Upcoming => query.filter(!Track::is_current(today) & Track::is_upcoming(today)),
            State::Over => query.filter(!Track::is_current(today) & !Track::is_upcoming(today)),
        })
        .when_some(filters.category, |query, category| query.filter(Track::category.eq(category)))
        .when_some(filters.outside, |query, playlist| {
            query.filter(db::raw!("id NOT IN (SELECT track_id FROM playlist_tracks WHERE playlist_id = {playlist})"))
        })
        .when(true, |query| match (filters.sort, filters.descending) {
            (Sort::Artist, false) => {
                query.order_by(db::raw!("artist IS NULL")).order_by(db::raw!("artist COLLATE NOCASE"))
            }
            (Sort::Artist, true) => query.order_by(db::raw!("artist COLLATE NOCASE").desc()),
            (Sort::Title, false) => query,
            (Sort::Title, true) => query.order_by(db::raw!("title COLLATE NOCASE").desc()),
            (Sort::Duration, false) => query.order_by(Track::duration_ms.asc()),
            (Sort::Duration, true) => query.order_by(Track::duration_ms.desc()),
            (Sort::Added, false) => query.order_by(Track::added_at.asc()),
            (Sort::Added, true) => query.order_by(Track::added_at.desc()),
        })
        .order_by(db::raw!("title COLLATE NOCASE"))
        .order_by(Track::id.asc())
        .paginate(filters.per_page)
        .await?;
    Ok(Json(tracks))
}

pub async fn show(track: Track) -> Json<Track> {
    Json(track)
}

pub async fn update(
    channels: Inject<Channels>,
    station: Station,
    mut track: Track,
    Valid(input): Valid<Texts>,
) -> laravel::Result<Json<Track>> {
    update!(track { edited: true, ..input }).await?;
    channels.of(&station).refresh();
    Ok(Json(track))
}

#[laravel::input]
#[validate(authenticated)]
pub struct Periods {
    /// Empty: no limit.
    #[serde(default)]
    #[validate(max_items(20))]
    periods: Vec<PeriodInput>,
}

#[laravel::input]
pub struct PeriodInput {
    starts_on: Option<Date>,
    ends_on: Option<Date>,
    /// From 0 (Monday) to 6 (Sunday).
    #[serde(default)]
    #[validate(max_items(7))]
    days: Vec<u8>,
    #[serde(default)]
    #[validate(max_items(10))]
    hours: Vec<HoursInput>,
}

/// Minutes since midnight. An end at or before the start is on the next day.
#[laravel::input]
pub struct HoursInput {
    #[validate(required, between(0, 1439))]
    starts_at: u32,
    #[validate(required, between(0, 1440))]
    ends_at: u32,
}

impl From<PeriodInput> for Period {
    fn from(input: PeriodInput) -> Self {
        let hours = input.hours.into_iter().map(|HoursInput { starts_at, ends_at }| Hours { starts_at, ends_at });
        Self { starts_on: input.starts_on, ends_on: input.ends_on, days: input.days, hours: hours.collect() }
    }
}

/// Say when an ad or a podcast may go on air. A podcast has a first and a last day, and nothing else.
pub async fn set_periods(
    channels: Inject<Channels>,
    station: Station,
    mut track: Track,
    Valid(input): Valid<Periods>,
) -> laravel::Result<Json<Track>> {
    if !track.category.has_periods() {
        invalid!(periods => "Only ads and podcasts have periods.");
    }
    let periods: Vec<Period> = input.periods.into_iter().map(Period::from).collect();
    let has_dates_alone = |period: &Period| period.days.is_empty() && period.hours.is_empty();
    if track.category == Category::Podcast && !(periods.len() < 2 && periods.iter().all(has_dates_alone)) {
        invalid!(periods => "A podcast has one period, with a first and a last day.");
    }
    if !periods.iter().all(Period::is_valid) {
        invalid!(periods => "One of the periods ends before it starts, or has a day that does not exist.");
    }
    update!(track { periods }).await?;
    channels.of(&station).refresh();
    Ok(Json(track))
}

/// Delete the file of a track from the music folder. There is no way back.
pub async fn destroy(channels: Inject<Channels>, station: Station, track: Track) -> laravel::Result<NoContent> {
    library::remove(&channels, &station, vec![track]).await
}
