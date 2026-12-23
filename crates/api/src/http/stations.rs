// SPDX-License-Identifier: AGPL-3.0-only
use crate::accounts;
use crate::channels::Channels;
use crate::config::{Radio, is_mount};
use crate::models::{Category, JingleUnit, Playlist, Station, Team};
use laravel::http::{Created, NoContent};
use laravel::model::{create, update};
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
    #[validate(exists(Playlist::id, filter = Playlist::station_id.eq(route::<Station>())))]
    playlist_id: Sometimes<Option<i64>>,
    #[validate(required, between(0.0, 15.0))]
    crossfade: Sometimes<f64>,
    normalize: Sometimes<bool>,
    #[validate(exists(Playlist::id, filter = Playlist::station_id.eq(route::<Station>())))]
    jingle_playlist_id: Sometimes<Option<i64>>,
    #[validate(required, between(1, 1440))]
    jingle_every: Sometimes<i64>,
    jingle_unit: Sometimes<JingleUnit>,
}

/// The settings of a station, and what the server makes of them.
#[derive(Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "api.ts"))]
pub struct StationDetails {
    #[serde(flatten)]
    station: Station,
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
    let name = slug(&input.name);
    let mount = match input.mount {
        Some(mount) => {
            check_mount(&mount)?;
            if is_taken(&mount).await? {
                invalid!(mount => "Another station already has this address.");
            }
            mount
        }
        None => {
            let mut mount = format!("/stream/{name}");
            let mut copy = 1;
            while is_taken(&mount).await? {
                copy += 1;
                mount = format!("/stream/{name}-{copy}");
            }
            mount
        }
    };
    let folder = new_folder(&channels, &name)?;
    let created =
        create!(Station { team_id: team.id, name: input.name, timezone: input.timezone, mount, folder: &folder }).await;
    if created.is_err() {
        // Empty, and nobody knows it.
        let _ = std::fs::remove_dir(channels.root().join(&folder));
    }
    let station = created?;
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
    update!(station { ..input }).await?;
    channels.of(&station).refresh();
    Ok(Json(details(station, &channels)))
}

/// Everything goes: settings, program, history, audience, and its folder of music when it is its own.
pub async fn destroy(channels: Inject<Channels>, station: Station) -> laravel::Result<NoContent> {
    accounts::delete_station(station, &channels).await?;
    Ok(NoContent)
}

async fn is_taken(mount: &str) -> laravel::Result<bool> {
    Station::query().filter(Station::mount.eq(mount)).exists().await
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

/// `Radio Été 80` becomes `radio-ete-80`.
fn slug(name: &str) -> String {
    let slug = name.ascii().slug();
    if slug.is_empty() { "station".into() } else { slug.chars().take(60).collect() }
}

/// Create a folder of music that nobody uses. Returns its name. Those of the categories belong to the first station.
fn new_folder(channels: &Channels, name: &str) -> laravel::Result<String> {
    std::fs::create_dir_all(channels.root())?;
    for copy in 1..1000 {
        let folder = if copy == 1 { name.to_owned() } else { format!("{name}-{copy}") };
        if Category::of(&format!("{folder}/")).is_some() {
            continue;
        }
        match std::fs::create_dir(channels.root().join(&folder)) {
            Ok(()) => return Ok(folder),
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(laravel::abort_with(503, format!("cannot create the music folder: {error}"))),
        }
    }
    Err(laravel::Error::msg("too many folders have this name"))
}
