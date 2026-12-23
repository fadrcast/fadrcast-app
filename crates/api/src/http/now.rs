use crate::models::{ListenerSession, Play, Station};
use crate::radio::current_play;
use fadrcast_engine::{Engine, EngineStatus};
use laravel::prelude::*;
use serde::Serialize;

/// Everything the home screen shows about the present.
#[derive(Serialize)]
pub struct Now {
    station: Station,
    engine: EngineStatus,
    track: Option<Play>,
    listeners: u64,
}

pub async fn show(engine: Inject<dyn Engine>) -> laravel::Result<Json<Now>> {
    let station = Station::current().await?;
    let engine = engine.status().borrow().clone();
    let track = current_play(station.id).await?;
    let listeners = ListenerSession::query()
        .filter(ListenerSession::station_id.eq(station.id) & ListenerSession::disconnected_at.is_null())
        .filter(ListenerSession::is_bot.eq(false))
        .count()
        .await?;
    Ok(Json(Now { station, engine, track, listeners }))
}
