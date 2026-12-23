// SPDX-License-Identifier: AGPL-3.0-only
//! Work of the server besides answering requests: the engine and what it reports.

use crate::audience::{Audience, now};
use crate::autodj::{AutoDj, Planner, Request};
use crate::config::Radio;
use crate::http::auth::{nobody_yet, setup_code};
use crate::library::Library;
use crate::models::{Dj, Play, Slot, Station};
use fadrcast_core::Error;
use fadrcast_engine::{Engine, EngineEvent, EngineState, Kind, LiquidsoapEngine, TrackStarted};
use laravel::db;
use laravel::hash;
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::rate_limit::{self, Limit};
use std::sync::Arc;
use std::time::Duration;
use tokio::signal::unix::{SignalKind, signal};
use tokio::sync::broadcast::error::RecvError;
use tokio::sync::watch;

pub async fn engine(container: laravel::container::Container) -> laravel::Result<Arc<dyn Engine>> {
    let config = container.config();
    let config = config.section::<Radio>().liquidsoap(&config.app)?;
    let program = container.resolve::<AutoDj>().await?;
    Ok(Arc::new(LiquidsoapEngine::new(config, program)))
}

/// Beats when something the home screen shows has changed.
#[derive(Default)]
pub struct Pulse(watch::Sender<()>);

impl Pulse {
    pub fn beat(&self) {
        self.0.send_replace(());
    }

    pub fn subscribe(&self) -> watch::Receiver<()> {
        self.0.subscribe()
    }
}

/// Resolves when the server is asked to stop.
pub async fn stopping() -> laravel::Result<()> {
    let (mut terminate, mut interrupt) = (signal(SignalKind::terminate())?, signal(SignalKind::interrupt())?);
    tokio::select! {
        _ = terminate.recv() => {}
        _ = interrupt.recv() => {}
    }
    Ok(())
}

/// Choose and record what goes on air, for as long as the server runs, then leave the air with it.
pub async fn run_engine(
    engine: Inject<dyn Engine>,
    autodj: Inject<AutoDj>,
    library: Inject<Library>,
    pulse: Inject<Pulse>,
) -> laravel::Result<()> {
    let station = Station::current().await?;
    let mut planner = Planner::new(library.media.clone());
    let mut requests = autodj.inbox.lock().await;
    let mut events = engine.events();
    let mut status = engine.status();
    let mut clock = Clock::default();
    let mut seconds = tokio::time::interval(Duration::from_secs(1));
    let stopping = stopping();
    tokio::pin!(stopping);
    end_play(station.id).await?;
    if nobody_yet().await? {
        tracing::warn!(code = setup_code(), "no account yet: open the interface and enter this code");
    }
    loop {
        tokio::select! {
            result = &mut stopping => {
                result?;
                // The guard may be starting it: it gives up at the same moment.
                while let Err(Error::Busy) = engine.stop().await {
                    tokio::time::sleep(Duration::from_millis(100)).await;
                }
                planner.reset().await?;
                return end_play(station.id).await;
            }
            Some(request) = requests.recv() => match request {
                Request::Next(answer) => {
                    // Without an answer, the engine plays any file: silence is worse than a wrong track.
                    let item = planner.next().await.unwrap_or_else(|error| {
                        tracing::error!(%error, "cannot choose the next track");
                        None
                    });
                    autodj.set_planned(item.as_ref());
                    let _ = answer.send(item);
                    pulse.beat();
                }
                // Checking a password takes time, on purpose: the next track must not wait for it.
                Request::Live { user, password, answer } => {
                    let autodj = laravel::resolve::<AutoDj>().await?;
                    laravel::task::spawn(async move {
                        let _ = answer.send(authorize(&autodj, &user, &password).await);
                    });
                }
                Request::Refresh => {
                    carry_on(planner.forget_planned().await);
                    engine.refresh();
                }
            },
            event = events.recv() => {
                match event {
                    Ok(EngineEvent::Track(track)) => carry_on(start_play(station.id, track, &autodj).await),
                    Ok(EngineEvent::LiveStarted) => {
                        clock.live = true;
                        carry_on(start_live(station.id, &autodj).await);
                    }
                    Ok(EngineEvent::LiveStopped) => {
                        clock.live = false;
                        carry_on(end_play(station.id).await);
                    }
                    Err(RecvError::Lagged(missed)) => tracing::warn!(missed, "tracks missing from the history"),
                    Err(RecvError::Closed) => return Ok(()),
                }
                pulse.beat();
            }
            Ok(()) = status.changed() => {
                let state = status.borrow_and_update().state;
                if matches!(state, EngineState::Stopped | EngineState::Error) {
                    clock.live = false;
                    carry_on(planner.reset().await);
                    autodj.set_planned(None);
                    carry_on(end_play(station.id).await);
                    pulse.beat();
                }
            }
            _ = seconds.tick() => {
                if carry_on(clock.tick(&mut planner, &*engine).await) {
                    pulse.beat();
                }
            }
        }
    }
}

/// A database in trouble costs a line of the history, never the program.
fn carry_on<T: Default>(result: laravel::Result<T>) -> T {
    result.unwrap_or_else(|error| {
        tracing::error!(%error, "the database did not follow what is on air");
        T::default()
    })
}

/// Watches the schedule, once a minute.
#[derive(Default)]
struct Clock {
    minute: i64,
    slot: Option<i64>,
    live: bool,
}

impl Clock {
    /// Returns whether another slot started.
    async fn tick(&mut self, planner: &mut Planner, engine: &dyn Engine) -> laravel::Result<bool> {
        let minute = now() / 60;
        if minute == self.minute {
            return Ok(false);
        }
        let first_time = std::mem::replace(&mut self.minute, minute) == 0;
        let station = Station::current().await?;
        let slot = Slot::at(station.id, station.local_minute(now())).await?;
        let before = std::mem::replace(&mut self.slot, slot.as_ref().map(|slot| slot.id));
        let changed = before != self.slot;
        if self.live {
            // The track prepared before the live waits for its end: the schedule may have moved on.
            if planner.is_outdated().await? {
                planner.forget_planned().await?;
                engine.refresh();
            }
            return Ok(changed);
        }
        let Some(slot) = slot.filter(|slot| slot.on_time && changed && !first_time) else {
            return Ok(changed);
        };
        // The track that follows was already chosen for this slot: its predecessor ends after the start.
        if current_play(station.id).await?.is_some_and(|play| play.playlist_id != Some(slot.playlist_id))
            && let Err(error) = engine.skip().await
        {
            tracing::warn!(%error, "cannot start the slot on time");
        }
        Ok(changed)
    }
}

/// Whether this person may take the air live.
async fn authorize(autodj: &AutoDj, username: &str, password: &str) -> bool {
    let check = async || -> laravel::Result<bool> {
        // The port is open to the world: guessing passwords must take forever.
        let attempts = format!("live:{}", username.chars().take(100).collect::<String>());
        if rate_limit::attempt(&attempts, Limit::per_minute(10)).await?.is_err() {
            tracing::warn!(username, "too many attempts to go live");
            return Ok(false);
        }
        let Some(mut dj) = Dj::query().filter(Dj::username.eq(username) & Dj::enabled.eq(true)).first().await? else {
            return Ok(false);
        };
        if !hash::check(password, &dj.password).await {
            return Ok(false);
        }
        rate_limit::clear(&attempts).await?;
        update!(dj { last_live_at: now() }).await?;
        *autodj.dj.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(dj);
        Ok(true)
    };
    check().await.unwrap_or_else(|error| {
        tracing::error!(%error, "cannot check a DJ");
        false
    })
}

/// Record who listens. Called again shortly after it fails, for instance when Icecast restarts.
pub async fn follow_audience(audience: Inject<Audience>) -> laravel::Result<()> {
    tokio::select! {
        result = stopping() => result,
        result = audience.follow() => result,
    }
}

async fn start_play(station_id: i64, track: TrackStarted, autodj: &AutoDj) -> laravel::Result<()> {
    let mut title = track.title;
    if track.kind == Kind::Live {
        // Streaming software often sends nothing, and the same title several times.
        if title.is_empty() {
            title = live_title(autodj);
        }
        let on_air = current_play(station_id).await?;
        if on_air.is_some_and(|play| play.kind == "live" && play.title == title && play.artist == track.artist) {
            return Ok(());
        }
    }
    end_play(station_id).await?;
    let station = Station::current().await?;
    // A track of the previous slot often ends after the start of the next one.
    let slot = Slot::at(station_id, station.local_minute(now()))
        .await?
        .filter(|slot| track.kind != Kind::Music || track.playlist_id == Some(slot.playlist_id));
    create!(Play {
        station_id,
        track_id: track.track_id,
        playlist_id: track.playlist_id,
        slot_id: slot.map(|slot| slot.id),
        kind: track.kind.as_str(),
        title,
        artist: track.artist,
        path: track.path,
        started_at: now(),
    })
    .await?;
    Ok(())
}

async fn start_live(station_id: i64, autodj: &AutoDj) -> laravel::Result<()> {
    let live = TrackStarted { kind: Kind::Live, title: live_title(autodj), ..TrackStarted::default() };
    start_play(station_id, live, autodj).await
}

fn live_title(autodj: &AutoDj) -> String {
    let dj = autodj.dj.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    dj.as_ref().map_or_else(|| "Live".into(), |dj| dj.name.clone())
}

async fn end_play(station_id: i64) -> laravel::Result<()> {
    let now = now();
    db::query!("UPDATE plays SET ended_at = {now} WHERE station_id = {station_id} AND ended_at IS NULL")
        .update()
        .await?;
    Ok(())
}

/// Keep the library in line with the music folder.
pub async fn scan_library(library: Inject<Library>) -> laravel::Result<()> {
    match library.scan().await {
        Ok(status) if status.done + status.missing > 0 => tracing::info!(?status, "library updated"),
        // Someone else started one.
        _ => {}
    }
    Ok(())
}

/// What is on air, if anything.
pub async fn current_play(station_id: i64) -> laravel::Result<Option<Play>> {
    Play::query()
        .filter(Play::station_id.eq(station_id) & Play::ended_at.is_null())
        .order_by(Play::id.desc())
        .first()
        .await
}
