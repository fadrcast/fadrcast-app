// SPDX-License-Identifier: AGPL-3.0-only
//! Work of the server besides answering requests: the engine of each station and what it reports.

use crate::audience::{Audience, now};
use crate::autodj::{AutoDj, Origin, Planner, Request};
use crate::channels::{Channel, Channels};
use crate::guard;
use crate::http::auth::{nobody_yet, setup_code};
use crate::interruptions::{self, Watch};
use crate::models::{Clock, Dj, MissReason, Play, Playlist, Reason, Slot, Station};
use fadrcast_core::Error;
use fadrcast_engine::{Engine, EngineEvent, EngineState, Kind, LiveDoor, TrackStarted};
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

/// Run every station, those created later included, for as long as the server does.
pub async fn run_stations(channels: Inject<Channels>) -> laravel::Result<()> {
    if nobody_yet().await? {
        tracing::warn!(code = setup_code(), "no account yet: open the interface and enter this code");
    }
    let _running = channels.shelter().watched().inspect_err(|error| {
        tracing::warn!(%error, "listeners may be cut when the standby program is updated");
    });
    for station in Station::query().get().await? {
        if !station.on_air {
            channels.let_go(station.id);
        }
        channels.of(&station);
    }
    let mut opened = channels.opened();
    let mut stations = Vec::new();
    let stopping = stopping();
    tokio::pin!(stopping);
    loop {
        opened.mark_unchanged();
        for channel in channels.all().into_iter().filter(|channel| channel.claim()) {
            stations.push(laravel::task::spawn(keep_running(channels.clone(), channel)));
        }
        tokio::select! {
            result = &mut stopping => {
                result?;
                // Each one leaves the air by itself.
                for station in stations {
                    let _ = station.await;
                }
                return Ok(());
            }
            _ = opened.changed() => {}
        }
    }
}

/// A station in trouble starts again, and disturbs no other.
async fn keep_running(channels: Inject<Channels>, channel: Arc<Channel>) {
    loop {
        let result = tokio::select! {
            result = run(&channel) => result,
            () = guard::keep_on_air(&channels, &channel) => return,
            () = channel.closed() => return,
        };
        match result {
            Ok(()) => return,
            Err(error) => tracing::error!(station = channel.station_id, %error, "a station stopped by itself"),
        }
        tokio::time::sleep(Duration::from_secs(3)).await;
    }
}

/// Let the DJs of every station in.
pub async fn open_live_door(door: Inject<Option<Arc<LiveDoor>>>) -> laravel::Result<()> {
    let Some(door) = &*door else { return stopping().await };
    tokio::select! {
        result = stopping() => result,
        result = door.serve() => Ok(result?),
    }
}

/// Choose and record what goes on air, for as long as the server runs, then leave the air with it.
async fn run(channel: &Arc<Channel>) -> laravel::Result<()> {
    let Channel { station_id, engine, autodj, library, pulse, .. } = &**channel;
    let (station_id, engine) = (*station_id, &**engine);
    let mut planner = Planner::new(station_id, library.media.clone());
    let mut requests = autodj.inbox.lock().await;
    let mut events = engine.events();
    let mut status = engine.status();
    let mut schedule = Schedule::default();
    let mut watch = Watch::default();
    let mut seconds = tokio::time::interval(Duration::from_secs(1));
    let stopping = stopping();
    tokio::pin!(stopping);
    autodj.set_upcoming(Vec::new());
    end_play(station_id).await?;
    loop {
        tokio::select! {
            result = &mut stopping => {
                result?;
                // The guard may be starting it: it gives up at the same moment.
                while let Err(Error::Busy) = engine.stop().await {
                    tokio::time::sleep(Duration::from_millis(100)).await;
                }
                planner.reset();
                return end_play(station_id).await;
            }
            Some(request) = requests.recv() => match request {
                Request::Next { after, cut, answer } => {
                    // Without an answer, the engine plays any file: silence is worse than a wrong track.
                    let item = planner.next(after, cut).await.unwrap_or_else(|error| {
                        tracing::error!(%error, "cannot choose the next track");
                        None
                    });
                    autodj.set_planned(item.as_ref());
                    let _ = answer.send(item);
                    foresee(&mut planner, autodj, schedule.live).await;
                    pulse.beat();
                }
                Request::Change(change, answer) => {
                    let outdated = planner.change(change, now());
                    let _ = answer.send(outdated.is_some());
                    foresee(&mut planner, autodj, schedule.live).await;
                    pulse.beat();
                    if outdated == Some(true) {
                        engine.refresh();
                    }
                }
                Request::Fork(answer) => {
                    let _ = answer.send(planner.fork(now()));
                }
                Request::Unreadable(number) => planner.leave_out(number),
                // Checking a password takes time, on purpose: the next track must not wait for it.
                Request::Live { user, password, answer } => {
                    let channel = channel.clone();
                    laravel::task::spawn(async move {
                        let _ = answer.send(authorize(&channel, &user, &password).await);
                    });
                }
                Request::Refresh => engine.refresh(),
            },
            event = events.recv() => {
                match event {
                    Ok(EngineEvent::Track(track)) => carry_on(start_play(station_id, track, autodj).await),
                    Ok(EngineEvent::LiveStarted) => {
                        schedule.live = true;
                        // They would come hours later.
                        if planner.has_guests() {
                            for name in planner.dismiss() {
                                carry_on(interruptions::note(station_id, &name, MissReason::Live, now()).await);
                            }
                            engine.refresh();
                        }
                        planner.pause(now());
                        carry_on(start_live(station_id, autodj).await);
                        foresee(&mut planner, autodj, true).await;
                    }
                    Ok(EngineEvent::LiveStopped) => {
                        schedule.live = false;
                        planner.resume(now());
                        carry_on(end_play(station_id).await);
                        foresee(&mut planner, autodj, false).await;
                    }
                    Err(RecvError::Lagged(missed)) => tracing::warn!(missed, "tracks missing from the history"),
                    Err(RecvError::Closed) => return Ok(()),
                }
                pulse.beat();
            }
            Ok(()) = status.changed() => {
                let state = status.borrow_and_update().state;
                if matches!(state, EngineState::Stopped | EngineState::Error) {
                    schedule.live = false;
                    planner.reset();
                    autodj.set_planned(None);
                    autodj.set_upcoming(Vec::new());
                    carry_on(end_play(station_id).await);
                    pulse.beat();
                }
            }
            _ = seconds.tick() => {
                if status.borrow().state == EngineState::Running {
                    let live = schedule.live;
                    carry_on(watch.tick(station_id, &mut planner, engine, live, now()).await);
                }
                schedule.cut_at = watch.cut_at;
                if carry_on(schedule.tick(station_id, &mut planner, engine).await) {
                    pulse.beat();
                }
            }
        }
    }
}

/// Tell what comes next, as far as it is known.
async fn foresee(planner: &mut Planner, autodj: &AutoDj, live: bool) {
    autodj.set_upcoming(carry_on(planner.look_ahead(now(), live).await));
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
pub struct Schedule {
    minute: i64,
    slot: Option<i64>,
    live: bool,
    /// When interruptions last cut the program.
    pub cut_at: i64,
}

impl Schedule {
    /// Returns whether another slot started.
    pub async fn tick(&mut self, station_id: i64, planner: &mut Planner, engine: &dyn Engine) -> laravel::Result<bool> {
        let minute = now() / 60;
        if minute == self.minute {
            return Ok(false);
        }
        let first_time = std::mem::replace(&mut self.minute, minute) == 0;
        let station = Station::find_or_fail(station_id).await?;
        let slot = Slot::at(station.id, station.local_minute(now())).await?;
        let before = std::mem::replace(&mut self.slot, slot.as_ref().map(|slot| slot.id));
        let changed = before != self.slot;
        if self.live {
            // The track prepared before the live waits for its end: the schedule may have moved on.
            if planner.is_outdated().await? {
                engine.refresh();
            }
            return Ok(changed);
        }
        let Some(slot) = slot.filter(|slot| slot.on_time && changed && !first_time) else {
            return Ok(changed);
        };
        // An interruption starts right now, and the slot comes after it.
        if self.cut_at == minute * 60 {
            return Ok(changed);
        }
        // The track that follows was already chosen for this slot: its predecessor ends after the start. An
        // interruption on air is not cut: advertisers paid for it.
        let must_leave = |play: Play| play.slot_id != Some(slot.id) && play.interruption.is_none();
        if current_play(station.id).await?.is_some_and(must_leave)
            && let Err(error) = engine.skip().await
        {
            tracing::warn!(%error, "cannot start the slot on time");
        }
        Ok(changed)
    }
}

/// Whether this person may take the air live.
async fn authorize(channel: &Channel, username: &str, password: &str) -> bool {
    let check = async || -> laravel::Result<bool> {
        // The port is open to the world: guessing passwords must take forever.
        let attempts = format!("live:{}:{}", channel.station_id, username.chars().take(100).collect::<String>());
        if rate_limit::attempt(&attempts, Limit::per_minute(10)).await?.is_err() {
            tracing::warn!(username, "too many attempts to go live");
            return Ok(false);
        }
        let known = Dj::station_id.eq(channel.station_id) & Dj::username.eq(username) & Dj::enabled.eq(true);
        let Some(mut dj) = Dj::query().filter(known).first().await? else { return Ok(false) };
        if !hash::check(password, &dj.password).await {
            return Ok(false);
        }
        rate_limit::clear(&attempts).await?;
        update!(dj { last_live_at: now() }).await?;
        *channel.autodj.dj.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(dj);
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

pub async fn start_play(station_id: i64, track: TrackStarted, autodj: &AutoDj) -> laravel::Result<()> {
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
    let station = Station::find_or_fail(station_id).await?;
    // Not the slot of this moment: a track of the previous one often ends after the start of the next one.
    let origin = Origin::parse(&track.origin);
    let slot = match origin.slot {
        Some(id) => Slot::find(id).await?,
        None if track.kind == Kind::Live => Slot::at(station_id, station.local_minute(now())).await?,
        None => None,
    };
    let playlist = match origin.playlist {
        Some(id) => Playlist::find(id).await?,
        None => None,
    };
    let clock = match origin.clock {
        Some(id) => Clock::find(id).await?.map(|clock| clock.name),
        None => None,
    };
    let name = playlist.as_ref().map(|playlist| playlist.name.clone());
    let reason = origin.reason.map(|reason| db::Json(Reason { clock, playlist: name, ..reason }));
    create!(Play {
        station_id,
        track_id: track.track_id,
        playlist_id: playlist.map(|playlist| playlist.id),
        slot_id: slot.map(|slot| slot.id),
        kind: track.kind.as_str(),
        title,
        artist: track.artist,
        path: track.path,
        interruption: origin.interruption,
        reason,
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

/// Keep the libraries in line with the music folders, one after the other.
pub async fn scan_libraries(channels: Inject<Channels>) -> laravel::Result<()> {
    for station in Station::query().get().await? {
        match channels.of(&station).library.scan().await {
            Ok(status) if status.done + status.missing > 0 => {
                tracing::info!(station = station.id, ?status, "library updated");
            }
            // Someone else started one.
            _ => {}
        }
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
