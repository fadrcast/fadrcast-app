// SPDX-License-Identifier: AGPL-3.0-only
use super::api_error;
use crate::audience::Audience;
use crate::config::Radio;
use crate::geo::message;
use crate::models::{GeoMode, Station};
use fadrcast_core::Error;
use laravel::db::Json as Stored;
use laravel::http::UploadedFile;
use laravel::model::update;
use laravel::prelude::*;
use laravel::validation::invalid;
use serde::Serialize;

#[derive(Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "api.ts"))]
pub struct Geo {
    /// The server has a country database: without one, everyone may listen.
    available: bool,
    /// It is set to use one, but cannot read it.
    unreadable: bool,
    /// Its name.
    source: Option<String>,
    mode: GeoMode,
    countries: Vec<String>,
    /// Someone recorded what a refused listener hears.
    message: bool,
}

#[laravel::input]
#[validate(authenticated)]
pub struct Rule {
    #[validate(required)]
    mode: GeoMode,
    #[serde(default)]
    countries: Vec<String>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct Message {
    #[validate(required, max_kilobytes(10_240))]
    message: UploadedFile,
}

fn state(station: &Station, audience: &Audience) -> Geo {
    let source = audience.country_source();
    Geo {
        available: source.is_some(),
        unreadable: source.is_none() && laravel::config().section::<Radio>().geoip_database.is_some(),
        source,
        mode: station.geo_mode,
        countries: station.geo_countries.as_ref().map(|countries| countries.0.clone()).unwrap_or_default(),
        message: message(station.id).is_file(),
    }
}

pub async fn show(audience: Inject<Audience>, station: Station) -> Json<Geo> {
    Json(state(&station, &audience))
}

pub async fn update(
    audience: Inject<Audience>,
    mut station: Station,
    Valid(input): Valid<Rule>,
) -> laravel::Result<Json<Geo>> {
    let Rule { mode, mut countries } = input;
    let is_code = |code: &String| code.len() == 2 && code.bytes().all(|byte| byte.is_ascii_uppercase());
    if !countries.iter().all(is_code) {
        invalid!(countries => "Expected codes of two capital letters, such as FR.");
    }
    countries.sort();
    countries.dedup();
    if mode != GeoMode::Off {
        if audience.country_source().is_none() {
            invalid!(mode => "This server has no country database: set GEOIP_DATABASE first.");
        }
        if countries.is_empty() {
            invalid!(countries => "Choose at least one country.");
        }
        // A refused listener is told why, rather than met with an error.
        if !message(station.id).is_file() {
            invalid!(mode => "Add the message that refused listeners will hear first.");
        }
    }
    update!(station { geo_mode: mode, geo_countries: Some(Stored(countries)) }).await?;
    // The rule is saved either way: it applies to whoever connects from now on.
    if let Err(error) = audience.turn_away(&station).await {
        tracing::warn!(station = station.id, %error, "those already listening could not be checked");
    }
    Ok(Json(state(&station, &audience)))
}

pub async fn set_message(
    audience: Inject<Audience>,
    station: Station,
    Valid(input): Valid<Message>,
) -> laravel::Result<Json<Geo>> {
    let (upload, target) = (input.message.path().to_owned(), message(station.id));
    let kept = laravel::task::spawn_blocking(move || keep(&upload, &target)).await?;
    match kept {
        Ok(true) => Ok(Json(state(&station, &audience))),
        Ok(false) => invalid!(message => "Expected an MP3 file."),
        Err(error) => Err(api_error(Error::Storage(format!("cannot keep the message: {error}")))),
    }
}

pub async fn clear_message(audience: Inject<Audience>, station: Station) -> laravel::Result<Json<Geo>> {
    if station.geo_mode != GeoMode::Off {
        invalid!(message => "Let every country in before removing the message.");
    }
    match std::fs::remove_file(message(station.id)) {
        Err(error) if error.kind() != std::io::ErrorKind::NotFound => {
            Err(api_error(Error::Storage(format!("cannot remove the message: {error}"))))
        }
        _ => Ok(Json(state(&station, &audience))),
    }
}

/// `false` when it is not MP3. Icecast runs as another user: it must be able to read the file.
fn keep(upload: &std::path::Path, target: &std::path::Path) -> std::io::Result<bool> {
    use std::os::unix::fs::PermissionsExt;

    if !fadrcast_library::is_mp3(upload) {
        return Ok(false);
    }
    if let Some(folder) = target.parent() {
        std::fs::create_dir_all(folder)?;
        std::fs::set_permissions(folder, std::fs::Permissions::from_mode(0o755))?;
    }
    // In one move: a listener never gets half a message.
    let partial = target.with_extension("part");
    std::fs::copy(upload, &partial)?;
    std::fs::set_permissions(&partial, std::fs::Permissions::from_mode(0o644))?;
    std::fs::rename(&partial, target)?;
    Ok(true)
}
