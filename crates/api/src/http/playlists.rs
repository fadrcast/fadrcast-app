// SPDX-License-Identifier: AGPL-3.0-only
use crate::channels::Channels;
use crate::models::{Category, Playlist, PlaylistTrack, Station, Track};
use laravel::db;
use laravel::http::Created;
use laravel::http::NoContent;
use laravel::model::{create, row, update};
use laravel::prelude::*;
use laravel::validation::{Sometimes, invalid};
use serde::Serialize;
use std::collections::{HashMap, HashSet};

/// More would make every change of the list slow.
const MAX_TRACKS: usize = 20_000;

#[laravel::input(fills = Playlist)]
#[validate(authenticated)]
pub struct NewPlaylist {
    #[validate(required, max_length(255), unique(Playlist::name, filter = Playlist::station_id.eq(route::<Station>())))]
    name: String,
    /// It never changes: the files would have to go.
    #[serde(default)]
    category: Category,
}

#[laravel::input(fills = Playlist)]
#[validate(authenticated)]
pub struct EditPlaylist {
    #[validate(required, max_length(255), unique(Playlist::name, ignore = route("playlist"), filter = Playlist::station_id.eq(route::<Station>())))]
    name: Sometimes<String>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct TrackList {
    #[serde(default)]
    track_ids: Vec<i64>,
}

#[derive(Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "api.ts"))]
pub struct Summary {
    #[serde(flatten)]
    playlist: Playlist,
    tracks_count: i64,
    /// Tracks that cannot play: file gone or unreadable.
    unplayable_count: i64,
    duration_ms: i64,
}

#[derive(Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "api.ts"))]
pub struct Details {
    #[serde(flatten)]
    playlist: Playlist,
    tracks: Vec<Track>,
}

#[derive(db::FromRow)]
struct Totals {
    playlist_id: i64,
    tracks: i64,
    unplayable: i64,
    duration_ms: i64,
}

pub async fn index(station: Station) -> laravel::Result<Json<Vec<Summary>>> {
    let playlists =
        Playlist::query().filter(Playlist::station_id.eq(station.id)).order_by(Playlist::name.asc()).get().await?;
    let totals = db::query!(
        "SELECT playlist_id, COUNT(*) AS tracks, SUM(missing OR error IS NOT NULL) AS unplayable,
         SUM(duration_ms) AS duration_ms
         FROM playlist_tracks JOIN tracks ON tracks.id = track_id GROUP BY playlist_id"
    )
    .select_as::<Totals>()
    .await?;
    let totals: HashMap<_, _> = totals.into_iter().map(|totals| (totals.playlist_id, totals)).collect();
    let summary = |playlist: Playlist| {
        let totals = totals.get(&playlist.id);
        Summary {
            tracks_count: totals.map_or(0, |totals| totals.tracks),
            unplayable_count: totals.map_or(0, |totals| totals.unplayable),
            duration_ms: totals.map_or(0, |totals| totals.duration_ms),
            playlist,
        }
    };
    Ok(Json(playlists.into_iter().map(summary).collect()))
}

pub async fn store(station: Station, Valid(input): Valid<NewPlaylist>) -> laravel::Result<Created<Playlist>> {
    if input.category == Category::Filler {
        invalid!(category => "Fillers have no playlist: the station chooses them by itself.");
    }
    Ok(Created(create!(Playlist { station_id: station.id, ..input }).await?))
}

pub async fn show(playlist: Playlist) -> laravel::Result<Json<Details>> {
    let id = playlist.id;
    let tracks = db::query!(
        "SELECT tracks.* FROM tracks JOIN playlist_tracks ON track_id = tracks.id
         WHERE playlist_id = {id} ORDER BY position"
    )
    .select_as::<Track>()
    .await?;
    Ok(Json(Details { playlist, tracks }))
}

pub async fn update(
    channels: Inject<Channels>,
    station: Station,
    mut playlist: Playlist,
    Valid(input): Valid<EditPlaylist>,
) -> laravel::Result<Json<Playlist>> {
    update!(playlist { ..input }).await?;
    channels.of(&station).refresh();
    Ok(Json(playlist))
}

/// The steps of clocks that played it go with it.
pub async fn destroy(channels: Inject<Channels>, station: Station, playlist: Playlist) -> laravel::Result<NoContent> {
    playlist.delete().await?;
    channels.of(&station).refresh();
    Ok(NoContent)
}

/// Set the whole list, in this order.
pub async fn replace_tracks(
    channels: Inject<Channels>,
    station: Station,
    playlist: Playlist,
    Valid(input): Valid<TrackList>,
) -> laravel::Result<Json<Details>> {
    write_tracks(&playlist, input.track_ids).await?;
    channels.of(&station).refresh();
    show(playlist).await
}

/// Add tracks at the end. Those already in the playlist stay where they are.
pub async fn add_tracks(
    channels: Inject<Channels>,
    station: Station,
    playlist: Playlist,
    Valid(input): Valid<TrackList>,
) -> laravel::Result<Json<Details>> {
    let mut ids = track_ids(playlist.id).await?;
    let present: HashSet<_> = ids.iter().copied().collect();
    ids.extend(input.track_ids.into_iter().filter(|id| !present.contains(id)));
    write_tracks(&playlist, ids).await?;
    channels.of(&station).refresh();
    show(playlist).await
}

pub async fn track_ids(playlist_id: i64) -> laravel::Result<Vec<i64>> {
    let tracks = PlaylistTrack::query()
        .filter(PlaylistTrack::playlist_id.eq(playlist_id))
        .order_by(PlaylistTrack::position.asc())
        .get()
        .await?;
    Ok(tracks.into_iter().map(|track| track.track_id).collect())
}

#[derive(db::FromRow)]
struct Last {
    id: i64,
    track_id: i64,
}

pub async fn write_tracks(playlist: &Playlist, ids: Vec<i64>) -> laravel::Result<()> {
    if ids.len() > MAX_TRACKS {
        invalid!(track_ids => format!("A playlist holds up to {MAX_TRACKS} tracks."));
    }
    if ids.iter().collect::<HashSet<_>>().len() != ids.len() {
        invalid!(track_ids => "The same track is there twice.");
    }
    let mut known = 0;
    for ids in ids.chunks(1000) {
        let known_ids = Track::id.is_in(ids.to_vec())
            & Track::station_id.eq(playlist.station_id)
            & Track::category.eq(playlist.category);
        known += Track::query().filter(known_ids).count().await?;
    }
    if known != ids.len() as u64 {
        invalid!(track_ids => "One of the tracks does not exist or is of another category.");
    }
    let id = playlist.id;
    db::transaction(async |_| {
        // Clocks and interruptions go on after the last track they played, wherever it is now.
        let last_of_interruptions = db::query!(
            "SELECT interruptions.id, playlist_tracks.track_id FROM interruptions JOIN playlist_tracks
             ON playlist_tracks.playlist_id = interruptions.playlist_id AND playlist_tracks.position = cursor
             WHERE interruptions.playlist_id = {id}"
        )
        .select_as::<Last>()
        .await?;
        let last = db::query!(
            "SELECT clock_cursors.id, track_id FROM clock_cursors JOIN playlist_tracks
             ON playlist_tracks.playlist_id = clock_cursors.playlist_id
             AND playlist_tracks.position = clock_cursors.position
             WHERE clock_cursors.playlist_id = {id}"
        )
        .select_as::<Last>()
        .await?;
        PlaylistTrack::query().filter(PlaylistTrack::playlist_id.eq(id)).delete().await?;
        for (chunk, ids) in ids.chunks(1000).enumerate() {
            let rows = ids.iter().enumerate().map(|(index, track_id)| {
                let position = (chunk * 1000 + index) as i64;
                row!(PlaylistTrack { playlist_id: id, track_id: *track_id, position })
            });
            PlaylistTrack::insert(rows).await?;
        }
        let position = |track_id: i64| ids.iter().position(|id| *id == track_id).map(|position| position as i64);
        for Last { id, track_id } in last {
            if let Some(position) = position(track_id) {
                db::query!("UPDATE clock_cursors SET position = {position} WHERE id = {id}").update().await?;
            }
        }
        for Last { id, track_id } in last_of_interruptions {
            if let Some(position) = position(track_id) {
                db::query!("UPDATE interruptions SET cursor = {position} WHERE id = {id}").update().await?;
            }
        }
        Ok(())
    })
    .await
}
