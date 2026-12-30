// SPDX-License-Identifier: AGPL-3.0-only
//! Plays the hours to come in a few seconds, without a sound: the real program, with a copy of the database in memory, a
//! clock that runs ahead, and an engine that only counts.

use crate::audience::{IMAGINED, now};
use crate::autodj::{AutoDj, Planner};
use crate::interruptions::{Agenda, Watch};
use crate::models::{MissReason, MissedInterruption, Play, Rule, Station, Track};
use crate::radio::{Schedule, start_play};
use fadrcast_engine::{Engine, EngineEvent, EngineStatus, Item, Kind, LEAD, Stream, TrackStarted};
use laravel::config::database::{ConnectionConfig, SqliteOptions};
use laravel::db;
use serde::Serialize;
use std::cell::Cell;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};
use tokio::sync::{Semaphore, broadcast, watch};
use tracing::instrument::WithSubscriber;
use tracing::subscriber::NoSubscriber;

/// One at a time on the server: the stations on air come first.
static TURN: Semaphore = Semaphore::const_new(1);

/// It stops there, and gives what it has: nobody waits longer for a page.
pub const PATIENCE: Duration = Duration::from_secs(60);

/// How long one waits for another to end.
const QUEUE: Duration = Duration::from_secs(20);

/// When there is nothing to play, seconds before looking again.
const SILENCE: f64 = 60.;

/// A track cut when less than this is left was over, in seconds.
const ENDING: f64 = 5.;

/// A track cut before this many seconds should have been a filler. A little less than what the program goes by, which
/// only knows about when a track will start.
const TOO_SHORT: f64 = 115.;

/// Music that comes back sooner than this comes from too short a playlist, in seconds.
const SOON: i64 = 3600;

/// The hours to come.
#[derive(Debug, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "api.ts"))]
pub struct Simulation {
    pub starts_at: i64,
    /// Sooner than asked when it took too long.
    pub ends_at: i64,
    /// In order. The first one is on air right now, if the station is.
    pub plays: Vec<Play>,
    /// Those cut by what starts on time, except the fillers: that is what they are for.
    pub cuts: Vec<Cut>,
    pub short_playlists: Vec<ShortPlaylist>,
    /// Interruptions without any file to play.
    pub empty_interruptions: Vec<EmptyInterruption>,
    /// Steps of the clocks of these hours that never play anything.
    pub empty_steps: Vec<EmptyStep>,
    pub silences: Vec<Silence>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "api.ts"))]
pub struct Cut {
    pub play_id: i64,
    /// Seconds nobody hears.
    pub left: i64,
    /// It had just started: a filler would have taken its place.
    pub needs_filler: bool,
}

/// Not enough music.
#[derive(Debug, Default, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "api.ts"))]
pub struct ShortPlaylist {
    /// Nothing: all the music of the station.
    pub playlist: Option<String>,
    /// How many times the gaps of the station had to shrink.
    pub eased: usize,
    /// How many times the same file came back in less than an hour.
    pub repeats: usize,
}

#[derive(Debug, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "api.ts"))]
pub struct EmptyInterruption {
    pub name: String,
    pub times: Vec<i64>,
}

#[derive(Debug, PartialEq, Eq, Serialize, db::FromRow)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "api.ts"))]
pub struct EmptyStep {
    pub clock_id: i64,
    pub clock: String,
    pub playlist: String,
}

/// Nothing at all to play: the engine takes any file.
#[derive(Debug, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "api.ts"))]
pub struct Silence {
    pub at: i64,
    pub ends_at: i64,
}

/// From now on, for so many seconds. `planner`: what chooses the program of the station, if it is on air.
pub async fn run(
    station: &Station,
    media: PathBuf,
    planner: Option<Planner>,
    seconds: i64,
) -> laravel::Result<Simulation> {
    static COUNT: AtomicU64 = AtomicU64::new(0);
    let Ok(_turn) = tokio::time::timeout(QUEUE, TURN.acquire()).await else {
        return Err(laravel::abort_with(409, "Another simulation is under way: try again in a moment."));
    };
    let name = format!("simulation-{}", COUNT.fetch_add(1, Ordering::Relaxed));
    let tables = Tables::read(station.id).await?;
    let copy = Copy::new(name.clone());
    let (id, starts_at) = (station.id, now());
    let simulation = async move {
        tables.write().await?;
        let planner = planner.unwrap_or_else(|| Planner::new(id, media));
        Stage::new(id, planner).play(starts_at, starts_at + seconds).await
    };
    // What it does is no news: nothing of it happens.
    let simulation = simulation.with_subscriber(NoSubscriber::default());
    let simulation = db::using_connection(name, IMAGINED.scope(Cell::new(starts_at), simulation)).await;
    drop(copy);
    simulation
}

/// A database in memory, for as long as this lives.
struct Copy(String);

impl Copy {
    fn new(name: String) -> Self {
        // Each connection would have its own database, and lose it when it closes.
        let mut config = ConnectionConfig::sqlite(SqliteOptions::new().foreign_keys(false)).max_connections(1);
        (config.idle_timeout, config.max_lifetime) = (None, None);
        db::manager().add_connection(&name, config);
        Self(name)
    }
}

impl Drop for Copy {
    fn drop(&mut self) {
        db::manager().remove_connection(&self.0);
    }
}

/// What the program reads or writes, and which rows of it: those of the station.
const TABLES: [(&str, &str); 13] = [
    ("stations", "id = ?"),
    ("tracks", "station_id = ?"),
    ("playlists", "station_id = ?"),
    ("playlist_tracks", "playlist_id IN (SELECT id FROM playlists WHERE station_id = ?)"),
    ("clocks", "station_id = ?"),
    ("clock_steps", "clock_id IN (SELECT id FROM clocks WHERE station_id = ?)"),
    ("clock_cursors", "clock_id IN (SELECT id FROM clocks WHERE station_id = ?)"),
    ("slots", "station_id = ?"),
    ("interruptions", "station_id = ?"),
    ("podcasts", "station_id = ?"),
    ("podcast_episodes", "podcast_id IN (SELECT id FROM podcasts WHERE station_id = ?)"),
    // The one on air. What a live interrupts starts again.
    ("plays", "station_id = ? AND ended_at IS NULL AND kind <> 'live'"),
    ("missed_interruptions", "station_id = ? AND 0"),
];

/// The tables of a station, on their way from a database to another.
struct Tables {
    /// What creates them.
    schema: Vec<String>,
    /// Orders that fill them, and their rows in JSON.
    rows: Vec<(String, String)>,
}

#[derive(db::FromRow)]
struct Text {
    text: String,
}

impl Tables {
    async fn read(station_id: i64) -> laravel::Result<Self> {
        let connection = db::default_connection()?;
        let run = |sql: String| connection.query(db::AssertSqlSafe(sql));
        let (mut schema, mut rows) = (Vec::new(), Vec::new());
        for (table, filter) in TABLES {
            // The table, then its indexes.
            let sql = "SELECT sql AS text FROM sqlite_master WHERE tbl_name = ? AND sql IS NOT NULL ORDER BY type DESC";
            schema.extend(run(sql.into()).bind(table).select_as::<Text>().await?.into_iter().map(|Text { text }| text));
            let sql = "SELECT name AS text FROM pragma_table_info(?)";
            let columns = run(sql.into()).bind(table).select_as::<Text>().await?;
            let names = columns.iter().map(|Text { text }| format!("\"{text}\"")).collect::<Vec<_>>().join(", ");
            let sql = format!("SELECT json_group_array(json_array({names})) FROM {table} WHERE {filter}");
            let json = run(sql).bind(station_id).scalar::<String>().await?.unwrap_or_default();
            let values = (0..columns.len()).map(|index| format!("value ->> {index}")).collect::<Vec<_>>().join(", ");
            rows.push((format!("INSERT INTO {table} ({names}) SELECT {values} FROM json_each(?)"), json));
        }
        Ok(Self { schema, rows })
    }

    async fn write(self) -> laravel::Result<()> {
        let connection = db::default_connection()?;
        for sql in self.schema {
            connection.query(db::AssertSqlSafe(sql)).statement().await?;
        }
        for (sql, json) in self.rows {
            connection.query(db::AssertSqlSafe(sql)).bind(json).statement().await?;
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug)]
enum Order {
    Skip,
    Cut(i64),
    Refresh,
}

/// Takes note of what it is asked.
#[derive(Default)]
struct Orders(Mutex<Vec<Order>>);

impl Orders {
    fn add(&self, order: Order) {
        self.0.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).push(order);
    }

    fn take(&self) -> Vec<Order> {
        std::mem::take(&mut *self.0.lock().unwrap_or_else(|poisoned| poisoned.into_inner()))
    }
}

#[async_trait::async_trait]
impl Engine for Orders {
    async fn start(&self, _: Stream) -> fadrcast_core::Result<()> {
        Ok(())
    }
    async fn stop(&self) -> fadrcast_core::Result<()> {
        Ok(())
    }
    async fn skip(&self) -> fadrcast_core::Result<()> {
        self.add(Order::Skip);
        Ok(())
    }
    fn cut(&self, at: i64) {
        self.add(Order::Cut(at));
    }
    fn refresh(&self) {
        self.add(Order::Refresh);
    }
    fn status(&self) -> watch::Receiver<EngineStatus> {
        watch::channel(EngineStatus::default()).1
    }
    fn events(&self) -> broadcast::Receiver<EngineEvent> {
        broadcast::channel(1).1
    }
}

struct OnAir {
    number: u64,
    /// Nothing: it is on air since before the simulation, or makes no sound.
    play_id: Option<i64>,
    kind: Kind,
    starts_at: f64,
    /// If nothing cuts it.
    ends_at: f64,
}

/// What the task of a station and its engine do together.
struct Stage {
    station_id: i64,
    planner: Planner,
    engine: Orders,
    autodj: AutoDj,
    watch: Watch,
    schedule: Schedule,
    on_air: Option<OnAir>,
    /// What comes after, and when.
    next: Option<Item>,
    next_at: f64,
    /// It cuts the one on air.
    is_cut: bool,
    cuts: Vec<Cut>,
    silences: Vec<Silence>,
}

impl Stage {
    fn new(station_id: i64, planner: Planner) -> Self {
        Self {
            station_id,
            planner,
            engine: Orders::default(),
            autodj: AutoDj::default(),
            watch: Watch::default(),
            schedule: Schedule::default(),
            on_air: None,
            next: None,
            next_at: 0.,
            is_cut: false,
            cuts: Vec::new(),
            silences: Vec::new(),
        }
    }

    async fn play(mut self, from: i64, until: i64) -> laravel::Result<Simulation> {
        let started = Instant::now();
        let station = Station::find_or_fail(self.station_id).await?;
        let moments = Agenda::load(&station).await?.moments(from, until + 60);
        self.watch = Watch::since(from);
        self.next_at = from as f64;
        if let Some((number, next_at)) = self.planner.on_air() {
            let ends_at = next_at.max(from) as f64;
            // Its beginning is not known here: too late to say that it should not have started.
            self.on_air = Some(OnAir { number, play_id: None, kind: Kind::Music, starts_at: 0., ends_at });
        }
        self.choose(false).await?;
        let (mut second, mut minutes) = (from, None);
        while second < until && started.elapsed() < PATIENCE {
            IMAGINED.with(|now| now.set(second));
            self.catch_up(second).await?;
            // The task of a station looks every second. Here, only when it would find something: the first time, then
            // as a minute that matters starts, or is about to.
            let ahead = (second / 60, (second + LEAD + self.planner.overlap()) / 60);
            if minutes.replace(ahead) != Some(ahead)
                && (second == from || moments.contains(&ahead.0) || moments.contains(&ahead.1))
            {
                self.watch.tick(self.station_id, &mut self.planner, &self.engine, false, second).await?;
                self.schedule.cut_at = self.watch.cut_at;
                self.schedule.tick(self.station_id, &mut self.planner, &self.engine).await?;
                for order in self.engine.take() {
                    self.obey(order, second).await?;
                }
                self.catch_up(second).await?;
            }
            second += 1;
        }
        self.report(from, second).await
    }

    /// Start everything that does in this second.
    async fn catch_up(&mut self, second: i64) -> laravel::Result<()> {
        while self.next_at < (second + 1) as f64 {
            self.start_next().await?;
        }
        Ok(())
    }

    /// Ask for what follows the item on air.
    async fn choose(&mut self, cut: bool) -> laravel::Result<()> {
        let number = self.on_air.as_ref().map(|on_air| on_air.number);
        self.next = self.planner.next(number, cut).await?;
        if let (Some(on_air), false) = (&self.on_air, self.is_cut) {
            self.next_at = on_air.ends_at - self.next.as_ref().map_or(0., |next| next.mix.seconds);
        }
        Ok(())
    }

    async fn obey(&mut self, order: Order, second: i64) -> laravel::Result<()> {
        match order {
            Order::Skip => (self.is_cut, self.next_at) = (true, second as f64),
            Order::Cut(at) => {
                (self.is_cut, self.next_at) = (true, at.max(second) as f64);
                self.choose(true).await?;
            }
            // What cuts already comes first.
            Order::Refresh if self.is_cut => {}
            Order::Refresh => self.choose(false).await?,
        }
        Ok(())
    }

    async fn start_next(&mut self) -> laravel::Result<()> {
        let at = self.next_at;
        let Some(item) = self.next.take() else {
            let ends_at = (at + SILENCE) as i64;
            match self.silences.last_mut().filter(|last| last.ends_at >= at as i64) {
                Some(last) => last.ends_at = ends_at,
                None => self.silences.push(Silence { at: at as i64, ends_at }),
            }
            (self.on_air, self.is_cut) = (None, false);
            self.next_at = at + SILENCE;
            return self.choose(false).await;
        };
        if let Some(OnAir { play_id: Some(play_id), kind, starts_at, ends_at, .. }) = self.on_air.take() {
            let left = ends_at - at - item.mix.seconds;
            if self.is_cut && left > ENDING && kind != Kind::Filler {
                let needs_filler = at - starts_at < TOO_SHORT;
                self.cuts.push(Cut { play_id, left: left.round() as i64, needs_filler });
            }
        }
        self.is_cut = false;
        let ends_at = match item.ends_at {
            Some(ends_at) => ends_at,
            None => Track::find_or_fail(item.track_id).await?.duration_ms as f64 / 1000.,
        };
        // Whatever its file says, time goes by.
        let seconds = (ends_at - item.starts_at).max(1.);
        let Item { number, kind, .. } = item;
        // The wait for a voice over its bed is no track.
        let play_id = if item.silent { None } else { Some(self.record(item).await?) };
        self.on_air = Some(OnAir { number, play_id, kind, starts_at: at, ends_at: at + seconds });
        self.choose(false).await?;
        self.next_at = self.next_at.max(at + 0.5);
        Ok(())
    }

    async fn record(&self, item: Item) -> laravel::Result<i64> {
        let track = TrackStarted {
            track_id: Some(item.track_id),
            origin: item.origin,
            kind: item.kind,
            title: item.title,
            artist: item.artist,
            path: String::new(),
        };
        start_play(self.station_id, track, &self.autodj).await?;
        Ok(db::query!("SELECT max(id) FROM plays").scalar::<i64>().await?.unwrap_or(0))
    }

    async fn report(self, starts_at: i64, ends_at: i64) -> laravel::Result<Simulation> {
        let mut plays = Play::query().order_by(Play::id.asc()).get().await?;
        if let (Some(last), Some(on_air)) = (plays.last_mut(), &self.on_air) {
            last.ended_at = last.ended_at.or(Some(on_air.ends_at as i64));
        }
        let missed = MissedInterruption::query()
            .filter(MissedInterruption::reason.eq(MissReason::Empty))
            .order_by(MissedInterruption::due_at.asc())
            .get()
            .await?;
        let mut empty_interruptions: Vec<EmptyInterruption> = Vec::new();
        for MissedInterruption { name, due_at, .. } in missed {
            match empty_interruptions.iter_mut().find(|other| other.name == name) {
                Some(other) => other.times.push(due_at),
                None => empty_interruptions.push(EmptyInterruption { name, times: vec![due_at] }),
            }
        }
        let on_air: HashSet<_> = plays.iter().filter_map(|play| play.reason.as_ref()?.clock.clone()).collect();
        let empty_steps = db::query!(
            "SELECT DISTINCT clocks.id AS clock_id, clocks.name AS clock, playlists.name AS playlist FROM clock_steps
             JOIN clocks ON clocks.id = clock_id JOIN playlists ON playlists.id = playlist_id
             WHERE NOT EXISTS (SELECT 1 FROM playlist_tracks JOIN tracks ON tracks.id = track_id
                               WHERE playlist_id = playlists.id AND NOT missing AND error IS NULL)
             ORDER BY clocks.name, playlists.name"
        );
        let mut empty_steps = empty_steps.select_as::<EmptyStep>().await?;
        empty_steps.retain(|step| on_air.contains(&step.clock));
        Ok(Simulation {
            starts_at,
            ends_at,
            short_playlists: short_playlists(&plays),
            plays,
            cuts: self.cuts,
            empty_interruptions,
            empty_steps,
            silences: self.silences,
        })
    }
}

/// Where music plays too often, the worst first.
fn short_playlists(plays: &[Play]) -> Vec<ShortPlaylist> {
    let mut last: HashMap<i64, i64> = HashMap::new();
    let mut short: Vec<ShortPlaylist> = Vec::new();
    for play in plays.iter().filter(|play| play.kind == "music") {
        let before = play.track_id.and_then(|id| last.insert(id, play.started_at));
        let Some(reason) =
            play.reason.as_ref().filter(|reason| !matches!(reason.rule, Rule::Hand | Rule::Interruption))
        else {
            continue;
        };
        let repeats = usize::from(before.is_some_and(|before| play.started_at - before < SOON));
        let eased = usize::from(reason.eased.is_some());
        if repeats + eased == 0 {
            continue;
        }
        match short.iter_mut().find(|other| other.playlist == reason.playlist) {
            Some(other) => (other.eased, other.repeats) = (other.eased + eased, other.repeats + repeats),
            None => short.push(ShortPlaylist { playlist: reason.playlist.clone(), eased, repeats }),
        }
    }
    short.sort_by_key(|playlist| std::cmp::Reverse(playlist.eased + playlist.repeats));
    short
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{Category, Clock, ClockStep, Interruption, Playlist, PlaylistTrack, Slot, StepMode};
    use laravel::model::{create, update};
    use laravel::testing::prelude::*;

    /// Monday 5 January 2026 at 10:00, in UTC.
    const TEN: i64 = 1_767_607_200;

    struct Music(PathBuf);

    impl Drop for Music {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    impl Music {
        fn new(name: &str) -> laravel::Result<Self> {
            let folder = std::env::temp_dir().join(format!("fadrcast-simulation-{name}-{}", std::process::id()));
            std::fs::create_dir_all(&folder)?;
            Ok(Self(folder))
        }

        async fn track(&self, name: &str, category: Category, seconds: i64) -> laravel::Result<i64> {
            crate::testing::station().await?;
            std::fs::write(self.0.join(name), "")?;
            let duration_ms = seconds * 1000;
            let track = create!(Track {
                station_id: 1,
                path: name,
                title: name,
                category,
                duration_ms,
                size: 0,
                modified_at: 0,
                fingerprint: name,
                added_at: 0,
            });
            Ok(track.await?.id)
        }

        async fn run(&self, hours: i64) -> laravel::Result<Simulation> {
            let station = crate::testing::station().await?;
            IMAGINED.scope(Cell::new(TEN), run(&station, self.0.clone(), None, hours * 3600)).await
        }
    }

    /// The usual clock plays this, one after the other.
    async fn usual(tracks: &[i64], mode: StepMode) -> laravel::Result<Station> {
        let mut station = crate::testing::station().await?;
        let playlist_id = create!(Playlist { station_id: 1, name: "Songs", category: Category::Music }).await?.id;
        for (position, track_id) in tracks.iter().enumerate() {
            create!(PlaylistTrack { playlist_id, track_id: *track_id, position: position as i64 }).await?;
        }
        let nothing = create!(Playlist { station_id: 1, name: "Nothing", category: Category::Jingle }).await?.id;
        let clock_id = create!(Clock { station_id: 1, name: "Day", color: 1 }).await?.id;
        create!(ClockStep { clock_id, playlist_id: nothing, position: 0, count: 1, mode: StepMode::Shuffle }).await?;
        create!(ClockStep { clock_id, playlist_id, position: 1, count: 2, mode }).await?;
        update!(station { timezone: "UTC", crossfade: 0., clock_id }).await?;
        Ok(station)
    }

    async fn interruption(name: &str, track_id: Option<i64>, starts_at: i64, on_time: bool) -> laravel::Result<()> {
        let days = db::Json((0..7).collect::<Vec<u8>>());
        create!(Interruption { station_id: 1, name, days, starts_at, on_time, track_id }).await?;
        Ok(())
    }

    /// Seconds after ten, title and rule.
    fn told(simulation: &Simulation) -> Vec<(i64, &str, Rule)> {
        let told = |play: &'_ Play| play.reason.as_ref().map(|reason| reason.rule).expect("a reason");
        simulation.plays.iter().map(|play| (play.started_at - TEN, play.title.as_str(), told(play))).collect()
    }

    #[laravel::test(app = crate::testing::create)]
    async fn an_hour_goes_by_as_it_would_on_air(_app: Application) -> laravel::Result<()> {
        let music = Music::new("hour")?;
        let mut tracks = Vec::new();
        for name in ["a", "b", "c"] {
            tracks.push(music.track(name, Category::Music, 600).await?);
        }
        usual(&tracks, StepMode::Sequential).await?;
        let news = music.track("news", Category::Podcast, 120).await?;
        interruption("News", Some(news), 10 * 60 + 25, true).await?;
        interruption("Weather", Some(news), 10 * 60 + 33, false).await?;
        interruption("Gone", None, 10 * 60 + 40, true).await?;

        let simulation = music.run(1).await?;
        let (order, news) = (Rule::Order, Rule::Interruption);
        assert_eq!(
            told(&simulation),
            [
                (0, "a", order),
                (600, "b", order),
                (1200, "c", order),
                (1500, "news", news),
                (1620, "a", order),
                (2220, "news", news),
                (2340, "b", order),
                (2940, "c", order),
                (3540, "a", order),
            ]
        );
        let reason = simulation.plays[1].reason.as_ref().expect("a reason");
        assert_eq!(
            (reason.clock.as_deref(), reason.step, reason.playlist.as_deref()),
            (Some("Day"), Some(2), Some("Songs"))
        );
        assert_eq!((simulation.starts_at, simulation.ends_at), (TEN, TEN + 3600));
        let [Cut { play_id, left, needs_filler }] = &simulation.cuts[..] else { panic!("{:?}", simulation.cuts) };
        assert_eq!((*play_id, *left, *needs_filler), (simulation.plays[2].id, 300, false));
        let empty = &simulation.empty_interruptions;
        assert_eq!((empty.len(), empty[0].name.as_str(), &empty[0].times[..]), (1, "Gone", &[TEN + 2400][..]));
        assert_eq!(
            simulation.empty_steps,
            [EmptyStep { clock_id: 1, clock: "Day".into(), playlist: "Nothing".into() }]
        );
        assert!(simulation.silences.is_empty());
        let short = &simulation.short_playlists[..];
        assert!(matches!(short, [ShortPlaylist { eased: 0, repeats: 4, .. }]), "{short:?}");

        // Nothing happened.
        assert_eq!(Play::query().count().await?, 0);
        assert_eq!(MissedInterruption::query().count().await?, 0);
        assert_eq!(Track::query().filter(Track::chosen_at.is_not_null()).count().await?, 0);
        assert_eq!(Interruption::query().filter(Interruption::done_at.gt(0)).count().await?, 0);
        assert!(Station::find_or_fail(1).await?.round.is_none());
        assert_eq!(db::manager().connection_names().iter().filter(|name| name.starts_with("simulation")).count(), 0);
        Ok(())
    }

    #[laravel::test(app = crate::testing::create)]
    async fn it_tells_when_a_filler_is_missing(_app: Application) -> laravel::Result<()> {
        let music = Music::new("filler")?;
        let song = music.track("song", Category::Music, 580).await?;
        usual(&[song], StepMode::Shuffle).await?;
        let news = music.track("news", Category::Podcast, 60).await?;
        interruption("News", Some(news), 10 * 60 + 10, true).await?;
        let simulation = music.run(1).await?;
        assert_eq!(
            told(&simulation)[..3],
            [(0, "song", Rule::Shuffle), (580, "song", Rule::Shuffle), (600, "news", Rule::Interruption)]
        );
        assert!(matches!(simulation.cuts[..], [Cut { left: 560, needs_filler: true, .. }]), "{:?}", simulation.cuts);

        music.track("filler", Category::Filler, 90).await?;
        let simulation = music.run(1).await?;
        assert_eq!(told(&simulation)[1].2, Rule::Filler);
        assert_eq!(told(&simulation)[2], (600, "news", Rule::Interruption));
        assert!(simulation.cuts.is_empty());
        Ok(())
    }

    #[laravel::test(app = crate::testing::create)]
    async fn a_slot_starts_on_time(_app: Application) -> laravel::Result<()> {
        let music = Music::new("slot")?;
        let (song, other) =
            (music.track("song", Category::Music, 700).await?, music.track("other", Category::Music, 700).await?);
        usual(&[song], StepMode::Shuffle).await?;
        let playlist_id = create!(Playlist { station_id: 1, name: "Others", category: Category::Music }).await?.id;
        create!(PlaylistTrack { playlist_id, track_id: other, position: 0 }).await?;
        let clock_id = create!(Clock { station_id: 1, name: "Noon", color: 1 }).await?.id;
        create!(ClockStep { clock_id, playlist_id, position: 0, count: 1, mode: StepMode::Shuffle }).await?;
        let days = db::Json(vec![0]);
        create!(Slot { station_id: 1, clock_id, days, starts_at: 630, ends_at: 660, on_time: true }).await?;
        let simulation = music.run(1).await?;
        let shuffle = Rule::Shuffle;
        assert_eq!(
            told(&simulation),
            [
                (0, "song", shuffle),
                (700, "song", shuffle),
                (1400, "song", shuffle),
                (1800, "other", shuffle),
                (2500, "other", shuffle),
                (3200, "other", shuffle)
            ]
        );
        assert_eq!(simulation.cuts.len(), 1);
        Ok(())
    }

    #[laravel::test(app = crate::testing::create)]
    async fn it_goes_on_from_what_is_on_air(_app: Application) -> laravel::Result<()> {
        let music = Music::new("fork")?;
        let mut tracks = Vec::new();
        for index in 0..12 {
            tracks.push(music.track(&format!("song {index}"), Category::Music, 200).await?);
        }
        let station = usual(&tracks, StepMode::Shuffle).await?;
        let mut planner = Planner::new(1, music.0.clone());
        IMAGINED
            .scope(Cell::new(TEN), async {
                let first = planner.next(None, false).await?.expect("a track");
                let second = planner.next(Some(first.number), false).await?.expect("a track");
                let upcoming = planner.look_ahead(TEN, false).await?;
                let simulation = run(&station, music.0.clone(), Some(planner.fork(TEN + 50)), 3600).await?;
                let titles: Vec<_> = simulation.plays.iter().map(|play| &play.title).take(3).collect();
                assert_eq!(titles, upcoming.iter().map(|item| &item.title).collect::<Vec<_>>());
                assert_eq!((titles[0], simulation.plays[0].started_at), (&second.title, TEN + 200));
                // What is on air chooses as if nothing had been asked.
                assert_eq!(planner.look_ahead(TEN, false).await?, upcoming);
                laravel::Result::Ok(())
            })
            .await
    }

    #[laravel::test(app = crate::testing::create)]
    async fn an_empty_station_is_silent(_app: Application) -> laravel::Result<()> {
        let simulation = Music::new("empty")?.run(1).await?;
        assert_eq!(simulation.silences, [Silence { at: TEN, ends_at: TEN + 3600 }]);
        assert!(simulation.plays.is_empty());
        Ok(())
    }
}
