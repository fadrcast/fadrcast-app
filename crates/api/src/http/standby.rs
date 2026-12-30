// SPDX-License-Identifier: AGPL-3.0-only
//! What listeners hear while the stream of their station is down.

use super::api_error;
use crate::channels::Channels;
use crate::config::Radio;
use crate::models::{LOUDNESS, Station};
use fadrcast_engine::IcecastClient;
use fadrcast_engine::standby::{encode, mount_of};
use fadrcast_library::{analyse, excerpt};
use laravel::http::UploadedFile;
use laravel::prelude::*;
use laravel::validation::invalid;
use serde::Serialize;

/// It is kept in memory, and nobody waits that long.
const LONGEST_MS: i64 = 5 * 60_000;

#[derive(Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "api.ts"))]
pub struct Standby {
    /// The station has a sound of its own: without one, its listeners hear nothing.
    sound: bool,
    /// Its listeners are kept if the stream stops now. Nothing is known off air, or while Icecast does not answer.
    ready: Option<bool>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct Sound {
    #[validate(required, max_kilobytes(51_200))]
    sound: UploadedFile,
}

async fn state(station: &Station, channels: &Channels) -> laravel::Result<Standby> {
    let icecast = laravel::config().section::<Radio>().icecast()?;
    let ready = match station.on_air {
        true => IcecastClient::new(&icecast).is_fed(&mount_of(&station.mount)).await.ok(),
        false => None,
    };
    Ok(Standby { sound: channels.shelter().sound(station.id).is_file(), ready })
}

pub async fn show(channels: Inject<Channels>, station: Station) -> laravel::Result<Json<Standby>> {
    Ok(Json(state(&station, &channels).await?))
}

pub async fn set_sound(
    channels: Inject<Channels>,
    station: Station,
    Valid(input): Valid<Sound>,
) -> laravel::Result<Json<Standby>> {
    let upload = input.sound.path().to_owned();
    // As loud as the music.
    let decoded = laravel::task::spawn_blocking(move || {
        let loudness = analyse(&upload)?.loudness;
        let long = loudness.duration_ms > LONGEST_MS;
        let wav = if long { None } else { Some(excerpt(&upload, 0, LONGEST_MS, loudness.gain(LOUDNESS))?) };
        fadrcast_core::Result::Ok(wav)
    });
    let wav = match decoded.await? {
        Ok(Some(wav)) => wav,
        Ok(None) => invalid!(sound => "This sound is longer than 5 minutes."),
        Err(_) => invalid!(sound => "This file is not a sound Fadrcast can read."),
    };
    let config = laravel::config();
    let radio = config.section::<Radio>();
    let command = radio.liquidsoap_program(&config.app).map_err(api_error)?;
    let shelter = channels.shelter();
    let folder = shelter.folder.join(format!("{}-{}", station.id, laravel::str::random(8)));
    let encoded = encode(&command, &folder, channels.root(), &wav).await;
    let _ = std::fs::remove_dir_all(&folder);
    shelter.set_sound(station.id, &encoded.map_err(api_error)?).map_err(api_error)?;
    Ok(Json(state(&station, &channels).await?))
}

pub async fn clear_sound(channels: Inject<Channels>, station: Station) -> laravel::Result<Json<Standby>> {
    channels.shelter().clear_sound(station.id).map_err(api_error)?;
    Ok(Json(state(&station, &channels).await?))
}
