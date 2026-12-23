// SPDX-License-Identifier: AGPL-3.0-only
use crate::audience;
use crate::autodj::AutoDj;
use crate::config::Radio;
use crate::models::{ListenerSession, Play, Playlist, Slot, Station};
use crate::radio::current_play;
use fadrcast_engine::{Engine, EngineStatus};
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
    /// The slot of the schedule at this time.
    slot: Option<CurrentSlot>,
    listeners: u64,
}

#[derive(Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "api.ts"))]
pub struct OnAir {
    #[serde(flatten)]
    play: Play,
    duration_ms: Option<i64>,
    playlist: Option<String>,
}

#[derive(Clone, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "api.ts"))]
pub struct Next {
    pub title: String,
    pub artist: Option<String>,
    #[cfg_attr(test, ts(type = "\"music\" | \"jingle\""))]
    pub kind: &'static str,
}

#[derive(Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "api.ts"))]
pub struct CurrentSlot {
    id: i64,
    playlist: String,
    ends_at: i64,
}

impl Now {
    pub async fn load(engine: &dyn Engine) -> laravel::Result<Self> {
        let station = Station::current().await?;
        let engine = engine.status().borrow().clone();
        let time = audience::now();
        let on_air = match current_play(station.id).await? {
            Some(play) => {
                let track = match play.track_id {
                    Some(id) => crate::models::Track::find(id).await?,
                    None => None,
                };
                let playlist = match play.playlist_id {
                    Some(id) => Playlist::find(id).await?,
                    None => None,
                };
                Some(OnAir {
                    duration_ms: track.map(|track| track.duration_ms),
                    playlist: playlist.map(|playlist| playlist.name),
                    play,
                })
            }
            None => None,
        };
        let slot = match Slot::at(station.id, station.local_minute(time)).await? {
            Some(slot) => Playlist::find(slot.playlist_id).await?.map(|playlist| CurrentSlot {
                id: slot.id,
                playlist: playlist.name,
                ends_at: slot.ends_at,
            }),
            None => None,
        };
        let listeners = ListenerSession::query()
            .filter(ListenerSession::station_id.eq(station.id) & ListenerSession::disconnected_at.is_null())
            .filter(ListenerSession::is_bot.eq(false))
            .count()
            .await?;
        Ok(Self {
            time,
            stream_url: laravel::config().section::<Radio>().stream_url(),
            next: laravel::resolve::<AutoDj>().await?.planned(),
            station,
            engine,
            on_air,
            slot,
            listeners,
        })
    }
}

pub async fn show(engine: Inject<dyn Engine>) -> laravel::Result<Json<Now>> {
    Ok(Json(Now::load(&*engine).await?))
}
