// SPDX-License-Identifier: AGPL-3.0-only
use crate::audience;
use crate::autodj::Upcoming;
use crate::channels::{Channel, Channels};
use crate::config::Radio;
use crate::interruptions::next_at;
use crate::models::{Clock, Interruption, ListenerSession, Play, Playlist, Slot, Station};
use crate::radio::current_play;
use fadrcast_engine::EngineStatus;
use laravel::prelude::*;
use serde::Serialize;

/// Everything the home screen shows about the present.
#[derive(Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "api.ts"))]
pub struct Now {
    /// Unix time of the server, in seconds: clocks of browsers are often wrong.
    time: i64,
    station: Station,
    /// Address of the stream, for the player.
    stream_url: String,
    engine: EngineStatus,
    on_air: Option<OnAir>,
    /// Chosen already, but it may still change.
    next: Option<Next>,
    /// That one and those after it, as far as anyone can tell.
    upcoming: Vec<Upcoming>,
    /// What the schedule plays at this time.
    clock: Option<CurrentClock>,
    /// The next one of the schedule.
    interruption: Option<NextInterruption>,
    listeners: u64,
}

#[derive(Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "api.ts"))]
pub struct OnAir {
    #[serde(flatten)]
    play: Play,
    duration_ms: Option<i64>,
    /// Name of its image, or of the one of the station.
    cover: Option<String>,
    playlist: Option<String>,
}

#[derive(Clone, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "api.ts"))]
pub struct Next {
    pub title: String,
    pub artist: Option<String>,
    #[cfg_attr(test, ts(type = "Category"))]
    pub kind: &'static str,
    /// Seconds of the item on air it plays over.
    #[serde(skip)]
    #[cfg_attr(test, ts(skip))]
    pub overlap: f64,
}

#[derive(Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "api.ts"))]
pub struct CurrentClock {
    name: String,
    color: i64,
    /// Minute of the day when its slot ends. Nothing: it plays outside of the schedule.
    ends_at: Option<i64>,
}

#[derive(Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "api.ts"))]
pub struct NextInterruption {
    name: String,
    /// Unix time.
    at: i64,
    on_time: bool,
}

impl Now {
    pub async fn load(station: Station, channel: &Channel) -> laravel::Result<Self> {
        let engine = channel.status();
        let time = audience::now();
        let on_air = match current_play(station.id).await? {
            Some(play) => {
                // How long a filler lasts is not known from its file.
                let track = match play.track_id.filter(|_| !play.is_filler()) {
                    Some(id) => crate::models::Track::find(id).await?,
                    None => None,
                };
                let playlist = match play.playlist_id {
                    Some(id) => Playlist::find(id).await?,
                    None => None,
                };
                Some(OnAir {
                    duration_ms: track.as_ref().map(|track| track.played_ms()),
                    cover: track.and_then(|track| track.cover).or_else(|| station.cover.clone()),
                    playlist: playlist.map(|playlist| playlist.name),
                    play,
                })
            }
            None => None,
        };
        let slot = Slot::at(station.id, station.local_minute(time)).await?;
        let clock = match slot.as_ref().map(|slot| slot.clock_id).or(station.clock_id) {
            Some(id) => Clock::find(id).await?,
            None => None,
        };
        let clock = clock.map(|clock| CurrentClock {
            name: clock.name,
            color: clock.color,
            ends_at: slot.map(|slot| slot.ends_at),
        });
        let interruptions = Interruption::query()
            .filter(Interruption::station_id.eq(station.id) & Interruption::active.eq(true))
            .order_by(Interruption::position.asc())
            .get()
            .await?;
        let next = |each: Interruption| {
            next_at(&each, &station, time).map(|at| NextInterruption { name: each.name, at, on_time: each.on_time })
        };
        let interruption = interruptions.into_iter().filter_map(next).min_by_key(|next| next.at);
        let listeners = ListenerSession::query()
            .filter(ListenerSession::station_id.eq(station.id) & ListenerSession::disconnected_at.is_null())
            .filter(ListenerSession::is_bot.eq(false))
            .count()
            .await?;
        Ok(Self {
            time,
            stream_url: laravel::config().section::<Radio>().stream_url(&station.mount),
            next: channel.autodj.planned(),
            upcoming: channel.autodj.upcoming(),
            station,
            engine,
            on_air,
            clock,
            interruption,
            listeners,
        })
    }
}

pub async fn show(channels: Inject<Channels>, station: Station) -> laravel::Result<Json<Now>> {
    let channel = channels.of(&station);
    Ok(Json(Now::load(station, &channel).await?))
}
