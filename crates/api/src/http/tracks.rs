// SPDX-License-Identifier: AGPL-3.0-only
use crate::channels::Channels;
use crate::models::{Category, Station, Track};
use laravel::db;
use laravel::http::NoContent;
use laravel::model::update;
use laravel::pagination::Paginator;
use laravel::prelude::*;
use laravel::validation::Sometimes;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum State {
    /// Can go on air.
    Playable,
    Missing,
    Error,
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

/// Forget a track whose file is gone. Files are never deleted.
pub async fn destroy(track: Track) -> laravel::Result<NoContent> {
    if !track.missing {
        return Err(laravel::abort_with(409, "The file is still in the music folder: remove it there first."));
    }
    track.delete().await?;
    Ok(NoContent)
}
