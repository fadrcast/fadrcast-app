//! Work of the server besides answering requests: the engine and what it reports.

use crate::audience::{Audience, now};
use crate::config::Radio;
use crate::models::{Play, Station};
use fadrcast_engine::{Engine, EngineEvent, EngineState, LiquidsoapEngine, TrackStarted};
use laravel::config::Section;
use laravel::db;
use laravel::model::create;
use laravel::prelude::*;
use std::sync::Arc;
use tokio::signal::unix::{SignalKind, signal};
use tokio::sync::broadcast::error::RecvError;

pub async fn engine(app: laravel::container::Container) -> laravel::Result<Arc<dyn Engine>> {
    let config = app.config();
    let engine = LiquidsoapEngine::new(config.section::<Radio>().liquidsoap(&config.app)?);
    Ok(Arc::new(engine))
}

/// Resolves when the server is asked to stop.
async fn stopping() -> laravel::Result<()> {
    let (mut terminate, mut interrupt) = (signal(SignalKind::terminate())?, signal(SignalKind::interrupt())?);
    tokio::select! {
        _ = terminate.recv() => {}
        _ = interrupt.recv() => {}
    }
    Ok(())
}

/// Record what goes on air, for as long as the server runs, then leave the air with it.
pub async fn run_engine(engine: Inject<dyn Engine>, radio: Section<Radio>) -> laravel::Result<()> {
    let station = Station::current().await?;
    let mut events = engine.events();
    let mut status = engine.status();
    let stopping = stopping();
    tokio::pin!(stopping);
    end_play(station.id).await?;
    if radio.autostart {
        laravel::task::background({
            let engine = laravel::resolve::<dyn Engine>().await?;
            async move { Ok(engine.start().await?) }
        })?;
    }
    loop {
        tokio::select! {
            result = &mut stopping => {
                result?;
                engine.stop().await?;
                return end_play(station.id).await;
            }
            event = events.recv() => match event {
                Ok(EngineEvent::Track(track)) => start_play(station.id, track).await?,
                Err(RecvError::Lagged(missed)) => tracing::warn!(missed, "tracks missing from the history"),
                Err(RecvError::Closed) => return Ok(()),
            },
            Ok(()) = status.changed() => {
                let state = status.borrow_and_update().state;
                if matches!(state, EngineState::Stopped | EngineState::Error) {
                    end_play(station.id).await?;
                }
            }
        }
    }
}

/// Record who listens. Called again shortly after it fails, for instance when Icecast restarts.
pub async fn follow_audience(audience: Inject<Audience>) -> laravel::Result<()> {
    tokio::select! {
        result = stopping() => result,
        result = audience.follow() => result,
    }
}

async fn start_play(station_id: i64, track: TrackStarted) -> laravel::Result<()> {
    end_play(station_id).await?;
    create!(Play {
        station_id,
        title: track.title,
        artist: Some(track.artist).filter(|artist| !artist.is_empty()),
        path: track.path,
        started_at: now(),
    })
    .await?;
    Ok(())
}

async fn end_play(station_id: i64) -> laravel::Result<()> {
    let now = now();
    db::query!("UPDATE plays SET ended_at = {now} WHERE station_id = {station_id} AND ended_at IS NULL")
        .update()
        .await?;
    Ok(())
}

/// The track on air, if any.
pub async fn current_play(station_id: i64) -> laravel::Result<Option<Play>> {
    Play::query()
        .filter(Play::station_id.eq(station_id) & Play::ended_at.is_null())
        .order_by(Play::id.desc())
        .first()
        .await
}
