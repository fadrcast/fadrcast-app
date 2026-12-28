// SPDX-License-Identifier: AGPL-3.0-only
use super::api_error;
use crate::channels::Channels;
use crate::library::{self, ScanStatus};
use crate::models::{Category, Station, Track};
use laravel::db;
use laravel::http::Created;
use laravel::http::UploadedFile;
use laravel::prelude::*;
use laravel::validation::invalid;
use serde::Serialize;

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

#[derive(Serialize)]
pub struct Received {
    /// Paths in the music folder.
    files: Vec<String>,
}

pub async fn status(channels: Inject<Channels>, station: Station) -> Json<ScanStatus> {
    Json(channels.of(&station).library.status())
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
