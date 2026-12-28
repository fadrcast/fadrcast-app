// SPDX-License-Identifier: AGPL-3.0-only
use super::api_error;
use crate::channels::Channels;
use crate::covers;
use crate::models::{Station, Track};
use crate::radio::current_play;
use laravel::http::{File, Redirect, UploadedFile};
use laravel::model::update;
use laravel::prelude::*;
use laravel::validation::invalid;

#[laravel::input]
#[validate(authenticated)]
pub struct Image {
    #[validate(required, image, max_kilobytes(10_240))]
    image: UploadedFile,
}

/// An image never changes: another one has another name.
pub async fn show(Params(name): Params<String>) -> laravel::Result<File> {
    if !covers::is_name(&name) {
        return Err(laravel::abort(404));
    }
    let file = covers::folder().join(&name);
    if !file.is_file() {
        return Err(laravel::abort(404));
    }
    Ok(File::new(file).with_header("cache-control", "public, max-age=31536000, immutable"))
}

/// The image of what is on air: an address that stays the same, for a site or an application.
pub async fn on_air(station: Station) -> laravel::Result<Redirect> {
    let play = current_play(station.id).await?;
    let track = match play.filter(|play| !play.is_filler()).and_then(|play| play.track_id) {
        Some(id) => Track::find(id).await?,
        None => None,
    };
    let cover = track.and_then(|track| track.cover).or(station.cover).ok_or_else(|| laravel::abort(404))?;
    Ok(Redirect::to(format!("/covers/{cover}.jpg")).with_header("cache-control", "no-store"))
}

/// The image of the station at an address that stays the same when it changes: its logo in directories.
pub async fn logo(station: Station) -> laravel::Result<File> {
    let cover = station.cover.ok_or_else(|| laravel::abort(404))?;
    let file = covers::folder().join(format!("{cover}.jpg"));
    if !file.is_file() {
        return Err(laravel::abort(404));
    }
    Ok(File::new(file).with_header("cache-control", "public, max-age=3600"))
}

pub async fn set_track(
    channels: Inject<Channels>,
    station: Station,
    track: Track,
    Valid(input): Valid<Image>,
) -> laravel::Result<Json<Track>> {
    let cover = keep(&input.image).await?;
    choose(&channels, &station, track, Some(cover)).await
}

/// Without an image, even if the file holds one.
pub async fn clear_track(channels: Inject<Channels>, station: Station, track: Track) -> laravel::Result<Json<Track>> {
    choose(&channels, &station, track, None).await
}

async fn choose(
    channels: &Channels,
    station: &Station,
    mut track: Track,
    cover: Option<String>,
) -> laravel::Result<Json<Track>> {
    update!(track { cover, cover_source: "hand" }).await?;
    channels.of(station).pulse.beat();
    Ok(Json(track))
}

pub async fn set_station(
    channels: Inject<Channels>,
    mut station: Station,
    Valid(input): Valid<Image>,
) -> laravel::Result<Json<Station>> {
    let cover = keep(&input.image).await?;
    update!(station { cover }).await?;
    channels.of(&station).pulse.beat();
    Ok(Json(station))
}

pub async fn clear_station(channels: Inject<Channels>, mut station: Station) -> laravel::Result<Json<Station>> {
    update!(station { cover: None::<String> }).await?;
    channels.of(&station).pulse.beat();
    Ok(Json(station))
}

async fn keep(image: &UploadedFile) -> laravel::Result<String> {
    let (folder, file) = (covers::folder(), image.path().to_owned());
    let kept = laravel::task::spawn_blocking(move || {
        let image = std::fs::read(file).map_err(|error| fadrcast_core::Error::Storage(error.to_string()))?;
        covers::keep(&folder, &image)
    });
    match kept.await? {
        Ok(cover) => Ok(cover),
        Err(fadrcast_core::Error::Config(message)) => invalid!(image => message),
        Err(error) => Err(api_error(error)),
    }
}
