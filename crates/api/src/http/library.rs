// SPDX-License-Identifier: AGPL-3.0-only
use super::api_error;
use crate::channels::Channels;
use crate::library::{self, ScanStatus};
use crate::models::{Category, Station, Track, played_ms};
use fadrcast_library::Points;
use laravel::db;
use laravel::http::Created;
use laravel::http::NoContent;
use laravel::http::UploadedFile;
use laravel::prelude::*;
use laravel::validation::invalid;
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};

#[laravel::input]
#[validate(authenticated)]
pub struct Upload {
    #[validate(required, max_items(50))]
    files: Vec<UploadedFile>,
    #[serde(default)]
    category: Category,
}

/// How many files each category has.
#[derive(Default, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "api.ts"))]
pub struct Counts {
    music: i64,
    jingle: i64,
    podcast: i64,
    ad: i64,
    filler: i64,
}

#[laravel::input]
#[validate(authenticated)]
pub struct Move {
    #[validate(required, max_items(20_000), each(exists(Track::id, filter = Track::station_id.eq(route::<Station>()))))]
    track_ids: Vec<i64>,
    #[validate(required)]
    category: Category,
}

#[derive(Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "api.ts"))]
pub struct Moved {
    /// Names of the playlists the files had to leave: they are of another category.
    playlists: Vec<String>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct Selection {
    #[validate(required, max_items(20_000), each(exists(Track::id, filter = Track::station_id.eq(route::<Station>()))))]
    track_ids: Vec<i64>,
}

/// What would lose files if they were deleted.
#[derive(Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "api.ts"))]
pub struct Usage {
    /// Names.
    playlists: Vec<String>,
    /// Names of those that play one of the files, as content, intro, outro or bed.
    interruptions: Vec<String>,
}

/// What there is to choose from in a playlist of music, or in all the music of the station.
#[derive(Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "api.ts"))]
pub struct Variety {
    /// Nothing: all the music.
    playlist_id: Option<i64>,
    /// Different ones, among the files that can play.
    titles: usize,
    /// Each file without an artist counts for one.
    artists: usize,
    average_ms: i64,
}

#[derive(Serialize)]
pub struct Received {
    /// Paths in the music folder.
    files: Vec<String>,
}

pub async fn status(channels: Inject<Channels>, station: Station) -> Json<ScanStatus> {
    Json(channels.of(&station).library.status())
}

/// Whether the station has enough music for the gaps it asks for. What has none to play is not there.
pub async fn variety(station: Station) -> laravel::Result<Json<Vec<Variety>>> {
    #[derive(db::FromRow)]
    struct Row {
        playlist_id: Option<i64>,
        title: String,
        artist: Option<String>,
        duration_ms: i64,
        points: db::Json<Points>,
    }
    let (id, music) = (station.id, Category::Music);
    let rows = db::query!(
        "SELECT NULL AS playlist_id, title, artist, duration_ms, points FROM tracks
         WHERE station_id = {id} AND category = {music} AND NOT missing AND error IS NULL
         UNION ALL
         SELECT playlist_id, title, artist, duration_ms, points FROM tracks
         JOIN playlist_tracks ON track_id = tracks.id
         WHERE station_id = {id} AND category = {music} AND NOT missing AND error IS NULL"
    )
    .select_as::<Row>()
    .await?;
    let mut lists: BTreeMap<Option<i64>, Vec<Row>> = BTreeMap::new();
    for row in rows {
        lists.entry(row.playlist_id).or_default().push(row);
    }
    let count = |(playlist_id, rows): (Option<i64>, Vec<Row>)| {
        let (titles, artists) =
            fadrcast_schedule::variety(rows.iter().map(|row| (row.title.as_str(), row.artist.as_deref())));
        let duration: i64 = rows.iter().map(|row| played_ms(&row.points, row.duration_ms)).sum();
        Variety { playlist_id, titles, artists, average_ms: duration / rows.len() as i64 }
    };
    Ok(Json(lists.into_iter().map(count).collect()))
}

pub async fn scan(channels: Inject<Channels>, station: Station) -> laravel::Result<Json<ScanStatus>> {
    let library = channels.of(&station).library.clone();
    library.start()?;
    Ok(Json(library.status()))
}

/// Receive music files, then scan the library.
pub async fn upload(
    channels: Inject<Channels>,
    station: Station,
    Valid(input): Valid<Upload>,
) -> laravel::Result<Created<Received>> {
    receive(&channels, &station, &input.files, input.category).await
}

pub async fn receive(
    channels: &Channels,
    station: &Station,
    files: &[UploadedFile],
    category: Category,
) -> laravel::Result<Created<Received>> {
    let library = channels.of(station).library.clone();
    let files: Vec<_> = files.iter().map(|file| (file.client_name().to_owned(), file.path().to_owned())).collect();
    let stored = laravel::task::spawn_blocking({
        let library = library.clone();
        move || files.into_iter().map(|(name, path)| library.receive(&name, &path, category)).collect::<Vec<_>>()
    })
    .await?;
    if stored.iter().any(Result::is_ok) {
        library.start()?;
    }
    // Those that are fine are kept, even when another one is refused.
    let mut files = Vec::new();
    for file in stored {
        match file {
            Ok(path) => files.push(path),
            Err(fadrcast_core::Error::Config(message)) => invalid!(files => message),
            Err(error) => return Err(api_error(error)),
        }
    }
    Ok(Created(Received { files }))
}

pub async fn categories(station: Station) -> laravel::Result<Json<Counts>> {
    #[derive(db::FromRow)]
    struct Row {
        category: Category,
        tracks: i64,
    }
    let id = station.id;
    let rows = db::query!("SELECT category, COUNT(*) AS tracks FROM tracks WHERE station_id = {id} GROUP BY category");
    let mut counts = Counts::default();
    for row in rows.select_as::<Row>().await? {
        match row.category {
            Category::Music => counts.music = row.tracks,
            Category::Jingle => counts.jingle = row.tracks,
            Category::Podcast => counts.podcast = row.tracks,
            Category::Ad => counts.ad = row.tracks,
            Category::Filler => counts.filler = row.tracks,
        }
    }
    Ok(Json(counts))
}

pub async fn usage(_station: Station, Valid(input): Valid<Selection>) -> laravel::Result<Json<Usage>> {
    #[derive(db::FromRow)]
    struct Row {
        name: String,
    }
    let (mut playlists, mut interruptions) = (BTreeSet::new(), BTreeSet::new());
    for ids in input.track_ids.chunks(1000) {
        let rows = db::query!(
            "SELECT DISTINCT name FROM playlists JOIN playlist_tracks ON playlist_id = playlists.id
             WHERE track_id IN ({...ids})"
        );
        playlists.extend(rows.select_as::<Row>().await?.into_iter().map(|row| row.name));
        let rows = db::query!(
            "SELECT name FROM interruptions WHERE track_id IN ({...ids}) OR intro_id IN ({...ids})
             OR outro_id IN ({...ids}) OR bed_id IN ({...ids})"
        );
        interruptions.extend(rows.select_as::<Row>().await?.into_iter().map(|row| row.name));
    }
    Ok(Json(Usage { playlists: playlists.into_iter().collect(), interruptions: interruptions.into_iter().collect() }))
}

/// Delete files from the music folder. There is no way back.
pub async fn delete(
    channels: Inject<Channels>,
    station: Station,
    Valid(input): Valid<Selection>,
) -> laravel::Result<NoContent> {
    let mut tracks = Vec::new();
    for ids in input.track_ids.chunks(1000) {
        tracks.extend(Track::query().filter(Track::id.is_in(ids.to_vec())).get().await?);
    }
    remove(&channels, &station, tracks).await
}

pub async fn remove(channels: &Channels, station: &Station, tracks: Vec<Track>) -> laravel::Result<NoContent> {
    let channel = channels.of(station);
    let kept = library::delete(channel.library.media.clone(), tracks).await?;
    channel.refresh();
    if !kept.is_empty() {
        return Err(laravel::abort_with(409, "The server is not allowed to delete some of these files."));
    }
    Ok(NoContent)
}

/// Move files to a category. They stay where they are on the disk.
pub async fn sort(
    channels: Inject<Channels>,
    station: Station,
    Valid(input): Valid<Move>,
) -> laravel::Result<Json<Moved>> {
    let playlists = library::sort(input.track_ids, input.category).await?;
    channels.of(&station).refresh();
    Ok(Json(Moved { playlists }))
}
