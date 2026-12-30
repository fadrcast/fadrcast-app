// SPDX-License-Identifier: AGPL-3.0-only
use crate::accounts;
use crate::channels::Channels;
use crate::config::{Radio, is_mount};
use crate::models::{Clock, Directory, Station, Team};
use crate::stations::{self, is_taken};
use laravel::db;
use laravel::db::Json as Stored;
use laravel::http::{Created, NoContent};
use laravel::model::update;
use laravel::prelude::*;
use laravel::time::tz::TimeZone;
use laravel::validation::{Sometimes, invalid};
use serde::Serialize;

#[laravel::input]
#[validate(authenticated)]
pub struct NewStation {
    #[validate(required, max_length(255))]
    name: String,
    #[validate(required)]
    timezone: String,
    /// Mount point of its stream. Made from the name when it is not given.
    #[validate(max_length(100))]
    mount: Option<String>,
}

#[laravel::input(fills = Station)]
#[validate(authenticated)]
pub struct Settings {
    #[validate(required, max_length(255))]
    name: Sometimes<String>,
    #[validate(required)]
    timezone: Sometimes<String>,
    #[validate(required, max_length(100), unique(Station::mount, ignore = route("station")))]
    mount: Sometimes<String>,
    #[validate(exists(Clock::id, filter = Clock::station_id.eq(route::<Station>())))]
    clock_id: Sometimes<Option<i64>>,
    #[validate(required, between(0.0, 15.0))]
    crossfade: Sometimes<f64>,
    normalize: Sometimes<bool>,
    #[validate(between(6, 40))]
    bed_below: Sometimes<i64>,
    #[validate(between(0, 1440))]
    artist_gap: Sometimes<i64>,
    #[validate(between(0, 10_080))]
    title_gap: Sometimes<i64>,
    #[fill(skip)]
    #[validate(max_length(255))]
    website: Sometimes<Option<String>>,
    /// Separated by commas.
    #[fill(skip)]
    #[validate(max_length(200))]
    genres: Sometimes<Option<String>>,
    /// ISO 3166-1 code.
    #[fill(skip)]
    country: Sometimes<Option<String>>,
    /// ISO 639 codes, separated by commas.
    #[fill(skip)]
    #[validate(max_length(100))]
    languages: Sometimes<Option<String>>,
    /// Give that volume to the interruptions it already has.
    #[fill(skip)]
    #[serde(default)]
    apply_bed: bool,
}

/// The settings of a station, and what the server makes of them.
#[derive(Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "api.ts"))]
pub struct StationDetails {
    #[serde(flatten)]
    station: Station,
    /// What it says about itself to directories.
    directory: Directory,
    /// Address of the stream for listeners.
    stream_url: String,
    /// Folder of its music on the server.
    media: String,
    /// The folder is only for this station: it goes away with it.
    owns_media: bool,
    /// Where DJs connect, when the server lets them in.
    live: Option<LiveAccess>,
}

#[derive(Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "api.ts"))]
pub struct LiveAccess {
    port: u16,
    mount: String,
}

fn details(station: Station, channels: &Channels) -> StationDetails {
    let config = laravel::config();
    let radio = config.section::<Radio>();
    StationDetails {
        directory: station.description(),
        stream_url: radio.stream_url(&station.mount),
        media: channels.media(&station).display().to_string(),
        owns_media: !station.folder.is_empty(),
        live: radio.live_port.zip(channels.live_mount(&station)).map(|(port, mount)| LiveAccess { port, mount }),
        station,
    }
}

pub async fn show(channels: Inject<Channels>, station: Station) -> Json<StationDetails> {
    Json(details(station, &channels))
}

pub async fn store(
    channels: Inject<Channels>,
    team: Team,
    Valid(input): Valid<NewStation>,
) -> laravel::Result<Created<StationDetails>> {
    check_timezone(&input.timezone)?;
    if let Some(mount) = &input.mount {
        check_mount(mount)?;
        if is_taken(mount).await? {
            invalid!(mount => "Another station already has this address.");
        }
    }
    let NewStation { name, timezone, mount } = input;
    let station = stations::open(channels.root(), team.id, &name, &timezone, mount).await?;
    channels.of(&station);
    Ok(Created(details(station, &channels)))
}

pub async fn update(
    channels: Inject<Channels>,
    mut station: Station,
    Valid(input): Valid<Settings>,
) -> laravel::Result<Json<StationDetails>> {
    if let Sometimes::Present(timezone) = &input.timezone {
        check_timezone(timezone)?;
    }
    if let Sometimes::Present(mount) = &input.mount
        && *mount != station.mount
    {
        check_mount(mount)?;
        if station.on_air {
            // Listeners would lose the stream without knowing why.
            invalid!(mount => "Take the station off air to change its address.");
        }
    }
    let described = describe(&input, station.description())?;
    db::transaction(async |_| {
        update!(station { ..&input }).await?;
        if let Some(directory) = described.clone() {
            update!(station { directory: Some(Stored(directory)) }).await?;
        }
        if input.apply_bed {
            let Station { id, bed_below, .. } = station;
            db::query!("UPDATE interruptions SET bed_below = {bed_below} WHERE station_id = {id}").update().await?;
        }
        Ok(())
    })
    .await?;
    channels.of(&station).refresh();
    Ok(Json(details(station, &channels)))
}

/// Everything goes: settings, program, history, audience, and its folder of music when it is its own.
pub async fn destroy(channels: Inject<Channels>, station: Station) -> laravel::Result<NoContent> {
    accounts::delete_station(station, &channels).await?;
    Ok(NoContent)
}

/// The description of the station once these settings are applied, when they change it.
fn describe(input: &Settings, mut directory: Directory) -> laravel::Result<Option<Directory>> {
    let text = |value: &Sometimes<Option<String>>| match value {
        Sometimes::Present(value) => Some(value.as_deref().unwrap_or_default().trim().to_owned()),
        _ => None,
    };
    let before = directory.clone();
    if let Some(website) = text(&input.website) {
        let is_link = (website.starts_with("https://") || website.starts_with("http://"))
            && !website.contains(|c: char| c.is_whitespace() || c.is_control());
        if !(website.is_empty() || is_link) {
            invalid!(website => "Expected an address starting with https:// or http://.");
        }
        directory.website = website;
    }
    if let Some(genres) = text(&input.genres) {
        let genres = list(&genres);
        // Each of these values ends up in a header of one line.
        if genres.contains(char::is_control) {
            invalid!(genres => "Expected words separated by commas.");
        }
        directory.genres = genres;
    }
    if let Some(country) = text(&input.country) {
        if !(country.is_empty() || country.len() == 2 && country.bytes().all(|byte| byte.is_ascii_uppercase())) {
            invalid!(country => "Expected a code of two capital letters, such as FR.");
        }
        directory.country = country;
    }
    if let Some(languages) = text(&input.languages) {
        let languages = list(&languages.to_lowercase());
        let is_code = |code: &str| (2..=3).contains(&code.len()) && code.bytes().all(|byte| byte.is_ascii_lowercase());
        if !(languages.is_empty() || languages.split(',').all(is_code)) {
            invalid!(languages => "Expected codes such as fr or en, separated by commas.");
        }
        directory.languages = languages;
    }
    Ok((directory != before).then_some(directory))
}

/// `a , b,,c` becomes `a,b,c`.
fn list(values: &str) -> String {
    values.split(',').map(str::trim).filter(|value| !value.is_empty()).collect::<Vec<_>>().join(",")
}

fn check_mount(mount: &str) -> laravel::Result<()> {
    if !is_mount(mount) {
        invalid!(mount => "Expected something like /stream/my-radio: lowercase letters, digits and dashes.");
    }
    Ok(())
}

fn check_timezone(timezone: &str) -> laravel::Result<()> {
    if TimeZone::get(timezone).is_err() {
        invalid!(timezone => "This time zone does not exist. Expected a name such as Europe/Paris.");
    }
    Ok(())
}
