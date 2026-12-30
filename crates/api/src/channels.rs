// SPDX-License-Identifier: AGPL-3.0-only
//! One engine, one program and one library for each station.

use crate::autodj::AutoDj;
use crate::config::{Radio, is_public};
use crate::library::Library;
use crate::models::{Category, Station, Track};
use crate::radio::Pulse;
use fadrcast_core::Error;
use fadrcast_engine::{
    Engine, EngineState, EngineStatus, LiquidsoapConfig, LiquidsoapEngine, LiveDoor, Program, Shelter, Stream,
};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;
use tokio::sync::watch;

/// Makes the engine of a station. The tests have their own.
pub trait Launcher: Send + Sync {
    fn engine(&self, station_id: i64, media: PathBuf, program: Arc<dyn Program>) -> Arc<dyn Engine>;
}

/// Everything that runs for one station.
pub struct Channel {
    pub station_id: i64,
    pub engine: Arc<dyn Engine>,
    pub autodj: Arc<AutoDj>,
    pub library: Library,
    pub pulse: Pulse,
    /// Its tasks are running.
    claimed: AtomicBool,
    closed: watch::Sender<bool>,
}

impl Channel {
    pub fn status(&self) -> EngineStatus {
        self.engine.status().borrow().clone()
    }

    /// Take a change of the program into account from the next track on.
    pub fn refresh(&self) {
        self.autodj.refresh();
        self.pulse.beat();
    }

    /// Whether its tasks are still to be started. Only the first caller is told so.
    pub fn claim(&self) -> bool {
        !self.claimed.swap(true, Ordering::SeqCst)
    }

    /// Resolves when the station is deleted.
    pub async fn closed(&self) {
        let _ = self.closed.subscribe().wait_for(|closed| *closed).await;
    }
}

pub struct Channels {
    launcher: Arc<dyn Launcher>,
    data: PathBuf,
    media: PathBuf,
    shelter: Shelter,
    has_live: bool,
    most_on_air: usize,
    open: Mutex<HashMap<i64, Arc<Channel>>>,
    /// Stations that take a place on the server, running or trying to.
    on_air: Mutex<HashSet<i64>>,
    opened: watch::Sender<()>,
}

struct Liquidsoap(LiquidsoapConfig);

impl Launcher for Liquidsoap {
    fn engine(&self, station_id: i64, media: PathBuf, program: Arc<dyn Program>) -> Arc<dyn Engine> {
        let data = self.0.data.join("stations").join(station_id.to_string());
        Arc::new(LiquidsoapEngine::new(LiquidsoapConfig { data, media, ..self.0.clone() }, program))
    }
}

/// The port where DJs of every station connect, if there is one.
pub async fn live_door(container: laravel::container::Container) -> laravel::Result<Option<Arc<LiveDoor>>> {
    let config = container.config();
    let radio = config.section::<Radio>();
    Ok(radio.live_port.map(|port| Arc::new(LiveDoor::new(&radio.live_bind, port))))
}

pub async fn launcher(container: laravel::container::Container) -> laravel::Result<Arc<dyn Launcher>> {
    let config = container.config();
    let door = container.resolve::<Option<Arc<LiveDoor>>>().await?;
    Ok(Arc::new(Liquidsoap(config.section::<Radio>().liquidsoap(&config.app, (*door).clone())?)))
}

pub async fn service(container: laravel::container::Container) -> laravel::Result<Channels> {
    let config = container.config();
    let radio = config.section::<Radio>();
    // Said at the start rather than when someone goes on air.
    radio.icecast()?;
    Ok(Channels {
        launcher: container.resolve::<dyn Launcher>().await?,
        data: radio.data(&config.app).join("stations"),
        media: radio.media(&config.app),
        shelter: radio.shelter(&config.app),
        has_live: radio.live_port.is_some(),
        most_on_air: radio.stations_on_air,
        open: Mutex::default(),
        on_air: Mutex::default(),
        opened: watch::Sender::default(),
    })
}

fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

impl Channels {
    /// What runs for this station, ready to go on air.
    pub fn of(&self, station: &Station) -> Arc<Channel> {
        let mut open = locked(&self.open);
        if let Some(channel) = open.get(&station.id) {
            return channel.clone();
        }
        let media = self.media(station);
        let autodj = Arc::new(AutoDj::default());
        let channel = Arc::new(Channel {
            station_id: station.id,
            engine: self.launcher.engine(station.id, media.clone(), autodj.clone()),
            autodj,
            library: Library::new(station.id, media),
            pulse: Pulse::default(),
            claimed: AtomicBool::new(false),
            closed: watch::Sender::default(),
        });
        open.insert(station.id, channel.clone());
        drop(open);
        self.opened.send_replace(());
        channel
    }

    pub fn get(&self, station_id: i64) -> Option<Arc<Channel>> {
        locked(&self.open).get(&station_id).cloned()
    }

    pub fn all(&self) -> Vec<Arc<Channel>> {
        locked(&self.open).values().cloned().collect()
    }

    /// Tells each time a station opens.
    pub fn opened(&self) -> watch::Receiver<()> {
        self.opened.subscribe()
    }

    /// Folder of the music of the server.
    pub fn root(&self) -> &std::path::Path {
        &self.media
    }

    /// Folder of the music of a station.
    pub fn media(&self, station: &Station) -> PathBuf {
        if station.folder.is_empty() { self.media.clone() } else { self.media.join(&station.folder) }
    }

    /// Folder of the files generated for a station.
    pub fn data(&self, station_id: i64) -> PathBuf {
        self.data.join(station_id.to_string())
    }

    /// The address of its stream, which DJs of this station type in their streaming software, if the server lets them in.
    pub fn live_mount(&self, station: &Station) -> Option<String> {
        self.has_live.then(|| station.mount.clone())
    }

    /// Put a station on air, if the server can carry one more.
    pub async fn start(&self, station: &Station) -> fadrcast_core::Result<()> {
        {
            let mut on_air = locked(&self.on_air);
            if !on_air.contains(&station.id) && on_air.len() >= self.most_on_air {
                return Err(Error::Full(self.most_on_air));
            }
            on_air.insert(station.id);
        }
        let channel = self.of(station);
        let started = async {
            let backup =
                backup(station.id, &self.media(station)).await.map_err(|error| Error::Storage(error.to_string()))?;
            let (mount, name) = (station.mount.clone(), station.name.clone());
            let mut stream = Stream { mount, name, live_mount: self.live_mount(station), backup, ..Stream::default() };
            if let Some(directory) = &station.directory {
                let public_url = laravel::config().section::<Radio>().public_stream_url(&station.mount);
                let url = &laravel::config().app.url;
                // Sent only when there is an image: the address itself never changes.
                let logo = (station.cover.is_some() && is_public(url))
                    .then(|| format!("{}/stations/{}/logo.jpg", url.trim_end_matches('/'), station.id));
                directory.0.describe(&mut stream, public_url, logo);
            }
            // First: it may fall as soon as it streams. Better on air without a net than not at all.
            if let Err(error) = self.shelter.open(station.id, &station.mount) {
                tracing::error!(station = station.id, %error, "its listeners are not kept if it falls");
            }
            channel.engine.start(stream).await
        }
        .await;
        // Once launched, the engine keeps trying: it keeps its place.
        if channel.status().state == EngineState::Stopped {
            locked(&self.on_air).remove(&station.id);
            self.let_go(station.id);
        }
        started
    }

    pub async fn stop(&self, station: &Station) -> fadrcast_core::Result<()> {
        self.of(station).engine.stop().await?;
        self.let_go(station.id);
        locked(&self.on_air).remove(&station.id);
        Ok(())
    }

    /// Nobody waits for a station that left the air on purpose.
    pub fn let_go(&self, station_id: i64) {
        if let Err(error) = self.shelter.close(station_id) {
            tracing::error!(station = station_id, %error, "its listeners are kept waiting for nothing");
        }
    }

    /// What its listeners hear while it is down.
    pub fn shelter(&self) -> &Shelter {
        &self.shelter
    }

    /// Stop everything about a station that is about to be deleted.
    pub async fn close(&self, station: &Station) -> laravel::Result<()> {
        let channel = self.of(station);
        // First, so that nothing puts it back on air.
        channel.closed.send_replace(true);
        while let Err(error) = channel.engine.stop().await {
            let Error::Busy = error else { return Err(error.into()) };
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        self.let_go(station.id);
        locked(&self.on_air).remove(&station.id);
        locked(&self.open).remove(&station.id);
        Ok(())
    }
}

/// What the engine plays by itself while Fadrcast does not answer.
async fn backup(station_id: i64, media: &std::path::Path) -> laravel::Result<Vec<PathBuf>> {
    let tracks = Track::query().filter(Track::station_id.eq(station_id) & Track::is_playable()).get().await?;
    let station = Station::find_or_fail(station_id).await?;
    let local = station.local(crate::audience::now());
    // A station of talks has no music. Jingles and ads alone are not a program.
    let of = |category| tracks.iter().filter(move |track| track.category == category && track.is_open(local));
    let category = if of(Category::Music).next().is_some() { Category::Music } else { Category::Podcast };
    Ok(of(category).map(|track| media.join(&track.path)).collect())
}
