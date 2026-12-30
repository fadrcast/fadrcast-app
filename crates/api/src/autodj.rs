// SPDX-License-Identifier: AGPL-3.0-only
//! Chooses what goes on air: the schedule and its clocks, a few tracks ahead.

use crate::audience::now;
use crate::http::now::Next;
use crate::interruptions::{self, Agenda};
use crate::models::{
    Category, Clock, ClockStep, Dj, Interruption, Playlist, Point, Programme, Reason, Round, Rule, Station, StepMode,
    Track, played_ms,
};
use fadrcast_engine::{Bed, Item, Kind, Mix, Program};
use fadrcast_library::Points;
use fadrcast_schedule::{Candidate, Eased, Heard, Period, Pick, Spacing, fill, is_open, shuffle};
use laravel::db;
use laravel::model::update;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;
use std::sync::Mutex;
use tokio::sync::{mpsc, oneshot};

/// Files that vanished to skip before giving up.
const MAX_MISSING: usize = 50;

/// How long a file that the engine cannot open is left out, in seconds.
const LEFT_OUT: i64 = 600;

/// A track that would be cut before this many seconds does not start, if a filler can take its place.
const ENOUGH: i64 = 120;

/// What listeners read during a filler, with the name of the station.
const FILLER_TITLE: &str = "La suite arrive…";

/// Seconds after which a filler leaves by itself, when what it waits for does not come.
const PATIENCE: f64 = 10.;

/// Tracks of the clock that people can see coming.
const AHEAD: usize = 3;

/// Most lines of that list, with the interruptions and the changes of clock.
const MOST_AHEAD: usize = 15;

/// What the engine and the API ask to the task that holds the program.
pub enum Request {
    Next {
        /// The number of the item on air.
        after: Option<u64>,
        /// Whether that one is about to be cut.
        cut: bool,
        answer: oneshot::Sender<Option<Item>>,
    },
    /// The engine cannot play the item of this number.
    Unreadable(u64),
    Live {
        user: String,
        password: String,
        answer: oneshot::Sender<bool>,
    },
    /// A playlist, the schedule or a setting changed.
    Refresh,
    /// Someone changes what comes next. The answer: whether it was still to come.
    Change(Change, oneshot::Sender<bool>),
    /// Someone wants to know what the hours to come would be: a copy to play with.
    Fork(oneshot::Sender<Planner>),
}

/// What someone does to the tracks to come. A number is the `id` of an [`Upcoming`].
#[derive(Clone, Copy, Debug)]
pub enum Change {
    Remove(u64),
    Replace {
        id: u64,
        track_id: i64,
    },
    /// Forget what was chosen, by hand too.
    Redraw,
}

/// One of the things to come. The time is an estimate: people skip tracks, and go live.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "api.ts"))]
pub struct Upcoming {
    /// To change it. Nothing: it is not a turn of the clock.
    pub id: Option<u64>,
    /// Unix time. Unknown during a live.
    pub at: Option<i64>,
    /// When the next one starts, or when something cuts it. Unknown during a live, and for a clock.
    pub ends_at: Option<i64>,
    #[cfg_attr(test, ts(type = "Category | 'interruption' | 'clock'"))]
    pub kind: &'static str,
    /// Of the track, or the name of the interruption or of the clock that starts.
    pub title: String,
    pub artist: Option<String>,
    pub playlist: Option<String>,
    /// Someone chose it.
    pub by_hand: bool,
    /// It starts at that time whatever plays.
    pub on_time: bool,
    /// What follows cuts it.
    pub is_cut: bool,
}

impl Upcoming {
    fn new(kind: &'static str, title: String, at: Option<i64>) -> Self {
        Self {
            id: None,
            at,
            ends_at: None,
            kind,
            title,
            artist: None,
            playlist: None,
            by_hand: false,
            on_time: false,
            is_cut: false,
        }
    }
}

/// The engine calls it from its own tasks, where the database is out of reach: it passes messages.
pub struct AutoDj {
    outbox: mpsc::Sender<Request>,
    pub inbox: tokio::sync::Mutex<mpsc::Receiver<Request>>,
    /// The last person allowed to go live.
    pub dj: Mutex<Option<Dj>>,
    /// What comes after the item on air.
    planned: Mutex<Option<Next>>,
    /// Its track.
    held: Mutex<Option<i64>>,
    upcoming: Mutex<Vec<Upcoming>>,
}

impl Default for AutoDj {
    fn default() -> Self {
        let (outbox, inbox) = mpsc::channel(32);
        Self {
            outbox,
            inbox: inbox.into(),
            dj: Mutex::default(),
            planned: Mutex::default(),
            held: Mutex::default(),
            upcoming: Mutex::default(),
        }
    }
}

impl AutoDj {
    /// Take a change into account from the next track on.
    pub fn refresh(&self) {
        // When the queue is full, nobody is on air or a refresh is already waiting.
        let _ = self.outbox.try_send(Request::Refresh);
    }

    /// Returns whether it was still to come.
    pub async fn change(&self, change: Change) -> bool {
        let (answer, done) = oneshot::channel();
        self.outbox.send(Request::Change(change, answer)).await.is_ok() && done.await.unwrap_or(false)
    }

    /// A copy of what chooses the program. Nothing when the station is off the air.
    pub async fn fork(&self) -> Option<Planner> {
        // Off the air, nobody may answer.
        if self.upcoming().is_empty() {
            return None;
        }
        let (answer, planner) = oneshot::channel();
        self.outbox.send(Request::Fork(answer)).await.ok()?;
        planner.await.ok()
    }

    pub fn upcoming(&self) -> Vec<Upcoming> {
        self.upcoming.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).clone()
    }

    pub fn set_upcoming(&self, upcoming: Vec<Upcoming>) {
        *self.upcoming.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = upcoming;
    }

    pub fn planned(&self) -> Option<Next> {
        self.planned.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).clone()
    }

    /// Whether the engine is about to play this track: what it was told about the file must stay true.
    pub fn holds(&self, track_id: i64) -> bool {
        *self.held.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) == Some(track_id)
    }

    pub fn set_planned(&self, item: Option<&Item>) {
        *self.held.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = item.map(|item| item.track_id);
        let next = item.map(|item| Next {
            title: item.title.clone(),
            artist: item.artist.clone(),
            kind: item.kind.as_str(),
            overlap: item.mix.seconds,
        });
        *self.planned.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = next;
    }
}

#[async_trait::async_trait]
impl Program for AutoDj {
    async fn next(&self, after: Option<u64>, cut: bool) -> Option<Item> {
        let (answer, item) = oneshot::channel();
        self.outbox.send(Request::Next { after, cut, answer }).await.ok()?;
        item.await.ok()?
    }

    async fn unreadable(&self, number: u64) {
        let _ = self.outbox.send(Request::Unreadable(number)).await;
    }

    async fn authorize_live(&self, user: &str, password: &str) -> bool {
        let (answer, allowed) = oneshot::channel();
        let request = Request::Live { user: user.into(), password: password.into(), answer };
        self.outbox.send(request).await.is_ok() && allowed.await.unwrap_or(false)
    }
}

/// Who chose an item. The engine gives it back when the item goes on air.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Origin {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub playlist: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub slot: Option<i64>,
    /// Name of the interruption.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub interruption: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub clock: Option<i64>,
    /// Without the names of the clock and of the playlist.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<Reason>,
}

impl Origin {
    /// Empty when nobody chose: a live, or any file.
    pub fn parse(origin: &str) -> Self {
        serde_json::from_str(origin).unwrap_or_default()
    }
}

/// Where the program is at the end of an item.
#[derive(Debug, Clone, Default)]
struct Progress {
    /// When that is.
    ends_at: i64,
    last_artist: Option<String>,
    /// How the last one ends. Unknown at first, and after a silence.
    ending: Option<Ending>,
    /// How far the clock is. Unknown at first: the database remembers.
    round: Option<Round>,
}

/// What the end of an item asks to the one that follows, in seconds.
#[derive(Debug, Clone, Default)]
struct Ending {
    is_music: bool,
    /// From the point where the next track starts to the end.
    overlap: Option<f64>,
    by_hand: bool,
    crossfade: f64,
}

impl Ending {
    fn of(track: &Track, station: &Station) -> Self {
        let points = track.points.within(track.duration_ms);
        let end = points.end.unwrap_or(track.duration_ms);
        Self {
            is_music: track.category == Category::Music,
            overlap: points.next.map(|next| (end - next) as f64 / 1000.),
            by_hand: track.points_by_hand.contains(&Point::Next),
            // A short track is not made of transitions only.
            crossfade: station.crossfade.min(track.played_ms() as f64 / 3000.),
        }
    }

    /// The longest time something may play over it.
    fn tail(&self) -> f64 {
        self.overlap.unwrap_or(if self.is_music { self.crossfade } else { 0. })
    }

    /// How an item that ends like `next`, `seconds` long, starts over this one.
    fn mix(&self, next: &Self, seconds: f64) -> Mix {
        let both_music = self.is_music && next.is_music;
        let mix = match self.overlap {
            // A suggestion is made for music. Someone who chose the point heard what they wanted.
            Some(seconds) if self.by_hand || both_music => Mix { seconds, fade_in: false },
            _ if both_music => Mix { seconds: self.crossfade.min(next.crossfade), fade_in: true },
            _ => Mix::default(),
        };
        // Three tracks never play together.
        Mix { seconds: mix.seconds.min(seconds - next.tail()).max(0.), ..mix }
    }
}

/// Where a track is drawn from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Source {
    Library,
    Step { clock_id: i64, playlist_id: i64, mode: StepMode },
}

impl Source {
    /// The clock and the playlist that this one goes through, one track after the other.
    fn in_order(self) -> Option<(i64, i64)> {
        match self {
            Self::Step { clock_id, playlist_id, mode: StepMode::Sequential } => Some((clock_id, playlist_id)),
            _ => None,
        }
    }

    fn rule(self) -> Rule {
        match self {
            Self::Library | Self::Step { mode: StepMode::Shuffle, .. } => Rule::Shuffle,
            Self::Step { mode: StepMode::Sequential, .. } => Rule::Order,
            Self::Step { mode: StepMode::Latest, .. } => Rule::Latest,
        }
    }

    /// Whether any other track would do.
    fn is_random(self) -> bool {
        matches!(self, Self::Library | Self::Step { mode: StepMode::Shuffle, .. })
    }
}

/// A turn to come, and the track chosen for it.
#[derive(Clone, Debug)]
struct Draw {
    id: u64,
    source: Source,
    /// The track whose turn it is.
    place: i64,
    /// Another one when someone replaced it, and nothing when they removed it from what does not play at random.
    track_id: Option<i64>,
    /// Why the one whose turn it is came out.
    reason: Reason,
}

impl Draw {
    fn is_by_hand(&self) -> bool {
        self.track_id != Some(self.place)
    }
}

/// The program at a moment to come. Going further changes nothing to what is on air.
struct Course {
    progress: Progress,
    /// Drawn before, and waiting for their turn.
    waiting: Vec<Draw>,
    /// Those that found their turn, in order.
    placed: Vec<Draw>,
    /// How far the playlists that play in order are, when this went further than the database.
    cursors: HashMap<(i64, i64), i64>,
    count: u64,
}

impl Course {
    fn new_id(&mut self) -> u64 {
        self.count += 1;
        self.count
    }
}

/// What goes on air next.
struct Choice {
    track: Track,
    turn: Option<Turn>,
    draw: Option<Draw>,
    guest: Option<Guest>,
    /// A filler: the seconds before what it waits for.
    room: Option<i64>,
    /// What the schedule asks for at that time.
    programme: Option<Programme>,
}

impl Choice {
    fn wait(&self) -> Option<f64> {
        self.guest.as_ref().and_then(|guest| guest.wait)
    }

    fn seconds(&self) -> f64 {
        let seconds = self.wait().unwrap_or(self.track.played_ms() as f64 / 1000.);
        self.room.map_or(seconds, |room| seconds.min(room as f64 + PATIENCE))
    }

    fn ending(&self, station: &Station) -> Ending {
        // Nothing plays over a filler: it fades out before.
        let is_plain = self.wait().is_some() || self.room.is_some();
        if is_plain { Ending::default() } else { Ending::of(&self.track, station) }
    }

    /// Without names.
    fn reason(&self) -> Reason {
        let step = self.turn.as_ref().map(|turn| turn.round.step + 1);
        let reason = match (&self.guest, &self.draw, self.room) {
            (Some(_), ..) => return Reason::new(Rule::Interruption),
            (None, _, Some(room)) => Reason { room: Some(room), ..Reason::new(Rule::Filler) },
            (None, Some(draw), None) if !draw.is_by_hand() => draw.reason.clone(),
            _ => Reason::new(Rule::Hand),
        };
        Reason { step, ..reason }
    }

    /// Where the program is once it played.
    fn after(&self, mut progress: Progress, ending: Ending) -> Progress {
        if let Some(turn) = &self.turn {
            progress.round = Some(turn.round.clone());
        }
        if self.track.category == Category::Music && self.wait().is_none() {
            progress.last_artist = self.track.artist.clone();
        }
        progress.ending = Some(ending);
        progress
    }
}

/// An interruption to come.
struct Block {
    name: String,
    on_time: bool,
    seconds: i64,
}

/// What a clock plays next.
#[derive(Clone)]
struct Turn {
    playlist_id: i64,
    /// How far the clock is once it played.
    round: Round,
}

/// A track of an interruption, on its way.
#[derive(Clone)]
struct Guest {
    /// Never the same twice.
    id: u64,
    track_id: i64,
    interruption_id: i64,
    name: String,
    /// In its playlist, when it plays in order.
    position: Option<i64>,
    /// Whether the interruption starts with it.
    opens: bool,
    on_time: bool,
    /// What plays under it.
    bed: Option<Bed>,
    /// Not the track yet: its bed alone, for this many seconds.
    wait: Option<f64>,
}

/// What came out of a playlist, or of all the music.
struct Picked {
    position: i64,
    track: Track,
    eased: Option<Eased>,
}

/// A track that passes the time, and the seconds before what it waits for.
struct Filler {
    track: Track,
    room: i64,
}

/// An item given to the engine. Nothing is recorded before it goes on air: we may change our mind.
#[derive(Clone)]
struct Planned {
    number: u64,
    track_id: i64,
    seconds: i64,
    turn: Option<Turn>,
    draw: Option<Draw>,
    guest: Option<Guest>,
    /// What the schedule asked for at that time.
    programme: Option<Programme>,
    /// Where the program is once it played.
    then: Progress,
    recorded: bool,
}

/// The one on air, the one that follows, and those that a refresh replaced just when they started.
const MAX_PLANNED: usize = 8;

#[derive(Clone)]
pub struct Planner {
    station_id: i64,
    media: PathBuf,
    /// Where the program is once the item on air has played.
    progress: Progress,
    planned: VecDeque<Planned>,
    /// What plays before the clock goes on.
    guests: VecDeque<Guest>,
    /// Drawn and not heard yet, in order: when something comes before them, they keep their turn.
    drawn: Vec<Draw>,
    /// What the schedule asked for when the item on air was chosen. Unknown before the first one.
    programme: Option<Option<Programme>>,
    /// When the item given to the engine starts. Nothing: it has none.
    next_at: Option<i64>,
    /// During a live, the seconds that the item on air still has to play once it is over.
    left: Option<i64>,
    /// Tracks that someone removed from those to come, and when: they count as heard.
    passed_over: HashMap<i64, i64>,
    /// Tracks the engine could not open, and until when they are left out.
    unreadable: HashMap<i64, i64>,
    /// How long an artist and a title stayed away when those to come were drawn, in minutes.
    gaps: Option<(i64, i64)>,
    /// How many items it chose.
    count: u64,
}

impl Planner {
    pub fn new(station_id: i64, media: PathBuf) -> Self {
        Self {
            station_id,
            media,
            progress: Progress::default(),
            planned: VecDeque::new(),
            guests: VecDeque::new(),
            drawn: Vec::new(),
            programme: None,
            next_at: None,
            left: None,
            passed_over: HashMap::new(),
            unreadable: HashMap::new(),
            gaps: None,
            count: 0,
        }
    }

    /// Choose what follows the item of this number. The engine asks as soon as that one goes on air, and again
    /// after each refresh. `cut`: that item is about to be cut.
    pub async fn next(&mut self, after: Option<u64>, cut: bool) -> laravel::Result<Option<Item>> {
        let now = now();
        if let Some(on_air) = self.planned.iter_mut().find(|planned| Some(planned.number) == after)
            && !on_air.recorded
        {
            on_air.then.ends_at = now + on_air.seconds;
            self.left = self.left.map(|_| on_air.seconds);
            if let Err(error) = record(self.station_id, on_air).await {
                // In order, the same track would come again for ever: any file is better.
                if on_air.draw.as_ref().is_some_and(|draw| draw.source.in_order().is_some()) {
                    return Err(error);
                }
                // On a full disk, the program goes on without its memory.
                tracing::error!(%error, "what went on air is not recorded");
            }
            on_air.recorded = true;
            self.progress = on_air.then.clone();
            self.programme = Some(on_air.programme.clone());
            if let Some(guest) = &on_air.guest {
                self.guests.retain(|other| other.id != guest.id);
            }
            if let Some(Draw { id, source, .. }) = on_air.draw
                && let Some(index) = self.drawn.iter().position(|draw| draw.id == id)
            {
                // With those that were removed before it.
                let mut place = 0..;
                self.drawn.retain(|draw| place.next().is_some_and(|place| place > index) || draw.source != source);
            }
        }
        self.next_at = None;
        let starts_at = self.progress.ends_at.max(now);
        let station = Station::find_or_fail(self.station_id).await?;
        self.follow_gaps(&station);
        if self.progress.round.is_none() {
            self.progress.round = station.round.clone().map(|round| round.0);
        }
        let from = if cut { now } else { starts_at };
        while let Some(guest) = self.guests.front().cloned() {
            if let Some(track) = Track::find(guest.track_id).await?.filter(|track| self.is_playable(track)) {
                let programme = station.programme(starts_at).await?;
                let choice = Choice { track, turn: None, draw: None, guest: Some(guest), room: None, programme };
                self.next_at = Some(from);
                return Ok(Some(self.plan(&station, choice, cut)));
            }
            self.guests.pop_front();
        }
        let mut course = self.course();
        // The one on air may still have minutes to play when it is cut.
        let choice = self.advance(&station, &mut course, starts_at, Some(from)).await?;
        self.count = course.count;
        self.drawn = course.placed;
        self.drawn.append(&mut course.waiting);
        let Some(choice) = choice else {
            // Any file plays meanwhile.
            self.progress.ending = None;
            return Ok(None);
        };
        self.next_at = Some(from);
        Ok(Some(self.plan(&station, choice, cut)))
    }

    /// Forget what was drawn at random under other rules. What someone chose stays.
    fn follow_gaps(&mut self, station: &Station) {
        let gaps = (station.artist_gap, station.title_gap);
        if self.gaps.replace(gaps).is_some_and(|before| before != gaps) {
            self.drawn.retain(|draw| draw.is_by_hand() || !draw.source.is_random());
        }
    }

    /// How long music has to stay away for one that starts at this time. Nothing: the station has no such rule, or
    /// these are something else.
    async fn spacing(
        &self,
        station: &Station,
        candidates: &[(i64, Candidate)],
        at: i64,
        to_come: impl Iterator<Item = &Draw>,
    ) -> laravel::Result<Option<Spacing>> {
        let (artist, title) = (station.artist_gap * 60, station.title_gap * 60);
        if artist.max(title) == 0 || !candidates.iter().any(|(_, candidate)| candidate.is_music) {
            return Ok(None);
        }
        #[derive(db::FromRow)]
        struct Row {
            id: i64,
            title: String,
            artist: Option<String>,
            chosen_at: i64,
        }
        let (id, since, music) = (station.id, at - artist.max(title), Category::Music);
        let rows = db::query!(
            "SELECT id, title, artist, chosen_at FROM tracks
             WHERE station_id = {id} AND category = {music} AND chosen_at > {since}"
        );
        let rows = rows.select_as::<Row>().await?.into_iter();
        let mut heard: Vec<_> = rows
            .map(|Row { id, title, artist, chosen_at }| Heard { track_id: id, title, artist, at: chosen_at })
            .collect();
        // A few minutes away at most.
        let guests = self.guests.iter().map(|guest| guest.track_id);
        for id in to_come.filter_map(|draw| draw.track_id).chain(guests) {
            if let Some(track) = Track::find(id).await?.filter(|track| track.category == Category::Music) {
                heard.push(Heard { track_id: id, title: track.title, artist: track.artist, at });
            }
        }
        Ok(Some(Spacing { artist, title, at, heard }))
    }

    /// The program from the end of the item on air.
    fn course(&self) -> Course {
        Course {
            progress: self.progress.clone(),
            waiting: self.drawn.clone(),
            placed: Vec::new(),
            cursors: HashMap::new(),
            count: self.count,
        }
    }

    /// What the clocks play at this time. `from`: when it really starts, if the one before is about to be cut. Unknown
    /// during a live: there is nothing to wait for.
    async fn advance(
        &self,
        station: &Station,
        course: &mut Course,
        at: i64,
        from: Option<i64>,
    ) -> laravel::Result<Option<Choice>> {
        let programme = station.programme(at).await?;
        let filler = match from {
            Some(from) => self.filler(station, from).await?,
            None => None,
        };
        let room = filler.as_ref().map(|filler| filler.room * 1000);
        let drawn = match &programme {
            Some(programme) => self.follow(station, course, programme, at, room).await?,
            None => None,
        };
        if let Some((draw, track, turn)) = drawn {
            return Ok(Some(Choice { track, turn: Some(turn), draw: Some(draw), guest: None, room: None, programme }));
        }
        // Without a clock, or when nothing in it can play.
        if programme.is_none() || filler.is_none() {
            let music = candidates(station, Pool::Category(Category::Music), at).await?;
            let spacing = self.spacing(station, &music, at, course.placed.iter().chain(&course.waiting)).await?;
            if let Some((draw, track)) = self.draw(course, Source::Library, 0, music, room, spacing).await? {
                return Ok(Some(Choice { track, turn: None, draw: Some(draw), guest: None, room: None, programme }));
            }
        }
        Ok(filler.map(|Filler { track, room }| Choice {
            track,
            turn: None,
            draw: None,
            guest: None,
            room: Some(room),
            programme,
        }))
    }

    /// The tracks to come, and what passes between them, chosen the way they will be.
    pub async fn look_ahead(&mut self, now: i64, live: bool) -> laravel::Result<Vec<Upcoming>> {
        let Some(next_at) = self.next_at else { return Ok(Vec::new()) };
        let station = Station::find_or_fail(self.station_id).await?;
        let agenda = Agenda::load(&station).await?;
        let mut course = self.course();
        let mut blocks = self.blocks(&station).await?;
        let mut programme = self.programme.clone();
        let mut upcoming: Vec<Upcoming> = Vec::new();
        let mut clock = now;
        let mut titles = 0;
        // First, the rest of the item on air.
        let mut seconds = if live { 0 } else { next_at - now };
        loop {
            let mut end = clock + seconds.max(0);
            if !live {
                let is_interruption = upcoming.last().is_some_and(|last| last.kind == "interruption");
                for minute in (clock / 60 + 1..=end / 60).map(|minute| minute * 60) {
                    let due = agenda.at(minute);
                    let slot = !is_interruption && agenda.slot_cuts(minute);
                    let cuts = minute < end && (slot || due.iter().any(|interruption| interruption.on_time));
                    let mut place = 0;
                    for interruption in due {
                        let seconds = self.length(&station, interruption, minute).await?;
                        // Nothing to play: it does not happen.
                        let Some(seconds) = seconds else { continue };
                        let on_time = interruption.on_time;
                        let index = if on_time { place } else { blocks.len() };
                        blocks.insert(index, Block { name: interruption.name.clone(), on_time, seconds });
                        place += usize::from(on_time);
                    }
                    if cuts && (slot || place > 0) {
                        end = minute;
                        if let Some(last) = upcoming.last_mut() {
                            last.is_cut = true;
                        }
                        break;
                    }
                }
            }
            clock = end;
            if let Some(last) = upcoming.last_mut() {
                last.ends_at = (!live).then_some(clock);
            }
            // What cuts the last one is worth a line.
            if titles == AHEAD && blocks.is_empty() || upcoming.len() >= MOST_AHEAD {
                break;
            }
            let at = (!live).then_some(clock);
            if let Some(Block { name, on_time, seconds: lasts }) = blocks.pop_front() {
                seconds = lasts;
                upcoming.push(Upcoming { on_time, ..Upcoming::new("interruption", name, at) });
                continue;
            }
            let from = (!live).then_some(clock);
            let Some(choice) = self.advance(&station, &mut course, clock, from).await? else { break };
            let before = programme.replace(choice.programme.clone());
            if !live
                && before.is_some_and(|before| before != choice.programme)
                && let Some(programme) = &choice.programme
                && let Some(clock) = Clock::find(programme.clock_id).await?
            {
                let on_time = programme.slot.is_some() && at.is_some_and(|at| agenda.slot_cuts(at / 60 * 60));
                upcoming.push(Upcoming { on_time, ..Upcoming::new("clock", clock.name, at) });
            }
            let ending = choice.ending(&station);
            seconds = if live { 0 } else { (choice.seconds() - ending.tail()).round() as i64 };
            course.progress = choice.after(course.progress, ending);
            let Choice { track, turn, draw, .. } = choice;
            let Some(draw) = draw else {
                upcoming.push(Upcoming::new("filler", FILLER_TITLE.into(), at));
                continue;
            };
            let playlist = match turn.filter(|_| !draw.is_by_hand()) {
                Some(turn) => Playlist::find(turn.playlist_id).await?.map(|playlist| playlist.name),
                None => None,
            };
            upcoming.push(Upcoming {
                id: Some(draw.id),
                artist: track.artist,
                playlist,
                by_hand: draw.is_by_hand(),
                ..Upcoming::new(track.category.kind().as_str(), track.title, at)
            });
            titles += 1;
        }
        self.count = course.count;
        // What found no turn is for a clock that will not play, or for a track that is gone.
        self.drawn = course.placed;
        Ok(upcoming)
    }

    /// The interruptions that already wait for their turn.
    async fn blocks(&self, station: &Station) -> laravel::Result<VecDeque<Block>> {
        let mut blocks: VecDeque<Block> = VecDeque::new();
        for Guest { track_id, name, opens, on_time, wait, .. } in &self.guests {
            let seconds = match wait {
                Some(wait) => wait.round() as i64,
                None => self.lasts(station, *track_id).await?,
            };
            match blocks.back_mut().filter(|_| !opens) {
                Some(block) => block.seconds += seconds,
                None => blocks.push_back(Block { name: name.clone(), on_time: *on_time && *opens, seconds }),
            }
        }
        Ok(blocks)
    }

    /// Seconds before something may follow this track.
    async fn lasts(&self, station: &Station, track_id: i64) -> laravel::Result<i64> {
        let Some(track) = Track::find(track_id).await?.filter(|track| self.is_playable(track)) else { return Ok(0) };
        Ok((track.played_ms() as f64 / 1000. - Ending::of(&track, station).tail()).round() as i64)
    }

    /// About how long an interruption lasts, in seconds. Nothing when it has no file to play.
    async fn length(&self, station: &Station, interruption: &Interruption, at: i64) -> laravel::Result<Option<i64>> {
        let files = self.files(station, interruption, at).await?;
        if files.is_empty() {
            return Ok(None);
        }
        let around = interruption.intro_id.into_iter().chain(interruption.outro_id);
        let mut seconds = interruption.bed_id.map_or(0, |_| interruption.bed_ahead.round() as i64);
        for id in files.into_iter().map(|(id, _)| id).chain(around) {
            seconds += self.lasts(station, id).await?;
        }
        Ok(Some(seconds))
    }

    /// Returns whether the item given to the engine is not the right one any more, or nothing when it is too late.
    pub fn change(&mut self, change: Change, now: i64) -> Option<bool> {
        let given = self.planned.back().filter(|planned| !planned.recorded).and_then(|planned| planned.draw.as_ref());
        let given = given.map(|draw| draw.id);
        self.passed_over.retain(|_, at| now - *at < 86_400);
        let (id, track_id) = match change {
            Change::Remove(id) => (id, None),
            Change::Replace { id, track_id } => (id, Some(track_id)),
            Change::Redraw => {
                let random = self.drawn.iter().filter(|draw| draw.source.is_random());
                self.passed_over.extend(random.filter_map(|draw| draw.track_id).map(|id| (id, now)));
                self.drawn.clear();
                return Some(true);
            }
        };
        let index = self.drawn.iter().position(|draw| draw.id == id && draw.track_id.is_some())?;
        let draw = &mut self.drawn[index];
        let is_random = draw.source.is_random();
        if is_random && let Some(before) = draw.track_id {
            self.passed_over.insert(before, now);
        }
        draw.track_id = track_id;
        if is_random && track_id.is_none() {
            // The following ones move up.
            self.drawn.remove(index);
        }
        Some(given == Some(id))
    }

    /// What passes the time from there to what cuts the program, when that is soon. Nothing without such files.
    async fn filler(&self, station: &Station, from: i64) -> laravel::Result<Option<Filler>> {
        let Some(room) = interruptions::next_cut(station, from, ENOUGH).await? else { return Ok(None) };
        let fillers = candidates(station, Pool::Category(Category::Filler), from).await?;
        let (long, short): (Vec<_>, Vec<_>) =
            fillers.into_iter().partition(|(_, filler)| filler.duration_ms >= room * 1000);
        let last_artist = self.progress.last_artist.as_deref();
        let picked = match self.pick(long, None, last_artist, None, None).await? {
            Some(picked) => Some(picked),
            None => self.pick(short, None, last_artist, None, None).await?,
        };
        Ok(picked.map(|Picked { track, .. }| Filler { track, room }))
    }

    /// The engine cannot play this item: without this, it would be chosen again for ever.
    pub fn leave_out(&mut self, number: u64) {
        if let Some(planned) = self.planned.iter().find(|planned| planned.number == number) {
            if let Some(Guest { id, wait: Some(_), .. }) = planned.guest {
                return self.guests.retain(|guest| guest.id != id);
            }
            tracing::warn!(track_id = planned.track_id, "track left out for ten minutes: the engine cannot open it");
            self.unreadable.insert(planned.track_id, now() + LEFT_OUT);
        }
    }

    fn is_left_out(&self, track_id: i64) -> bool {
        self.unreadable.get(&track_id).is_some_and(|until| now() < *until)
    }

    /// Start afresh: the engine stopped.
    pub fn reset(&mut self) {
        self.planned.clear();
        self.guests.clear();
        self.next_at = None;
        self.left = None;
        self.programme = None;
        self.progress.ends_at = 0;
        self.progress.ending = None;
    }

    /// A live takes the air: the item on air waits for its end.
    pub fn pause(&mut self, now: i64) {
        self.left = Some((self.progress.ends_at - now).max(0));
    }

    /// The live is over: the item goes on from where it was.
    pub fn resume(&mut self, now: i64) {
        let Some(left) = self.left.take() else { return };
        self.progress.ends_at = now + left;
        self.next_at = self.next_at.map(|_| now + left);
    }

    /// A copy, whose choices change nothing here. If someone is live, they are about to leave.
    pub fn fork(&self, now: i64) -> Self {
        let mut copy = self.clone();
        copy.resume(now);
        copy
    }

    /// The number of the item on air, and when the one after it starts.
    pub fn on_air(&self) -> Option<(u64, i64)> {
        let on_air = self.planned.iter().rev().find(|planned| planned.recorded)?;
        Some((on_air.number, self.next_at?))
    }

    /// Seconds before the end of the item on air from which the next one may play over it.
    pub fn overlap(&self) -> i64 {
        self.progress.ending.as_ref().map_or(0, |ending| ending.tail().ceil() as i64)
    }

    /// The files of an interruption at this time, with their positions when they play in order. Neither the intro nor
    /// the outro.
    async fn files(
        &self,
        station: &Station,
        interruption: &Interruption,
        at: i64,
    ) -> laravel::Result<Vec<(i64, Option<i64>)>> {
        let local = station.local(at);
        let mut files = Vec::new();
        if interruption.ads {
            // For the ads alone: the intro and the outro come on top.
            let room = interruption.max_seconds.unwrap_or(0) * 1000;
            let mut ads = interruptions::ads(station.id).await?;
            ads.retain(|ad| ad.is_open(local) && self.is_playable(ad));
            // Those of another break that is about to play come last.
            ads.sort_by_key(|ad| self.guests.iter().any(|guest| guest.track_id == ad.id));
            let durations: Vec<_> = ads.iter().map(Track::played_ms).collect();
            files.extend(fill(&durations, room).into_iter().map(|index| (ads[index].id, None)));
        } else if let Some(id) = interruption.track_id {
            let track = Track::find(id).await?;
            files.extend(track.filter(|track| self.is_playable(track) && track.is_open(local)).map(|_| (id, None)));
        } else if let Some(playlist_id) = interruption.playlist_id {
            let mut candidates = candidates(station, Pool::of(playlist_id, interruption.mode), at).await?;
            let in_order = interruption.mode == StepMode::Sequential;
            let is_random = interruption.mode == StepMode::Shuffle;
            let mut last = interruption.cursor.filter(|_| in_order).unwrap_or(-1);
            let coming = self.drawn.iter();
            let mut spacing = if is_random { self.spacing(station, &candidates, at, coming).await? } else { None };
            // Never the same file twice in a row of ads.
            while files.len() < interruption.count as usize {
                let (after, last_artist) = ((!is_random).then_some(last), self.progress.last_artist.as_deref());
                let chosen = self.pick(candidates.clone(), after, last_artist, None, spacing.as_ref()).await?;
                let Some(Picked { position, track, .. }) = chosen else { break };
                last = position;
                candidates.retain(|(_, candidate)| candidate.track_id != track.id);
                files.push((track.id, in_order.then_some(last)));
                if let Some(spacing) = &mut spacing {
                    spacing.heard.push(Heard { track_id: track.id, title: track.title, artist: track.artist, at });
                }
            }
        }
        Ok(files)
    }

    /// Prepare the files of an interruption, which play before anything else, or after the others waiting.
    /// Returns whether there are any at this time.
    pub async fn invite(&mut self, interruption: &Interruption, at: i64, first: bool) -> laravel::Result<bool> {
        let station = Station::find_or_fail(self.station_id).await?;
        let mut files = self.files(&station, interruption, at).await?;
        if files.is_empty() {
            return Ok(false);
        }
        let bed = self.bed(interruption, &station).await?;
        let voices = interruption.intro_id.iter().len()..interruption.intro_id.iter().len() + files.len();
        files.splice(0..0, interruption.intro_id.map(|id| (id, None)));
        files.extend(interruption.outro_id.map(|id| (id, None)));
        let place = if first { 0 } else { self.guests.len() };
        let mut guests = Vec::new();
        let mut waited = interruption.bed_ahead <= 0.;
        for (index, (track_id, position)) in files.into_iter().enumerate() {
            self.count += 1;
            let bed = bed.clone().filter(|_| interruption.bed_around || voices.contains(&index));
            let guest = Guest {
                id: self.count,
                track_id,
                interruption_id: interruption.id,
                name: interruption.name.clone(),
                position,
                opens: index == 0,
                on_time: interruption.on_time,
                bed,
                wait: None,
            };
            if guest.bed.is_some() && !waited {
                waited = true;
                self.count += 1;
                let wait = Some(interruption.bed_ahead);
                guests.push(Guest { id: self.count, position: None, wait, ..guest.clone() });
                guests.push(Guest { opens: false, ..guest });
            } else {
                guests.push(guest);
            }
        }
        for (index, guest) in guests.into_iter().enumerate() {
            self.guests.insert(place + index, guest);
        }
        Ok(true)
    }

    /// What plays under the voices of an interruption. They do without when its file cannot play.
    async fn bed(&mut self, interruption: &Interruption, station: &Station) -> laravel::Result<Option<Bed>> {
        let Some(id) = interruption.bed_id else { return Ok(None) };
        let Some(track) = Track::find(id).await?.filter(|track| self.is_playable(track)) else {
            tracing::warn!(name = interruption.name, "the bed of an interruption cannot play");
            return Ok(None);
        };
        self.count += 1;
        let (starts_at, ends_at) = track.played();
        Ok(Some(Bed {
            number: self.count,
            path: self.media.join(&track.path),
            gain: track.gain(station) - interruption.bed_below as f64,
            starts_at,
            ends_at,
        }))
    }

    pub fn has_guests(&self) -> bool {
        !self.guests.is_empty()
    }

    /// Give up what was invited. Returns the names of the interruptions nobody heard anything of.
    pub fn dismiss(&mut self) -> Vec<String> {
        self.guests.drain(..).filter(|guest| guest.opens).map(|guest| guest.name).collect()
    }

    fn is_playable(&self, track: &Track) -> bool {
        !track.missing && track.error.is_none() && !self.is_left_out(track.id) && self.media.join(&track.path).is_file()
    }

    /// During a live, the prepared track waits: whether the schedule moved on since it was chosen.
    pub async fn is_outdated(&mut self) -> laravel::Result<bool> {
        let Some(planned) = self.planned.back() else { return Ok(false) };
        self.progress.ends_at = now();
        let station = Station::find_or_fail(self.station_id).await?;
        Ok(station.programme(now()).await? != planned.programme)
    }

    /// What this clock plays now. Nothing when none of its playlists has a track that can play, or when its next track
    /// is longer than the room there is, in milliseconds.
    async fn follow(
        &self,
        station: &Station,
        course: &mut Course,
        programme: &Programme,
        at: i64,
        room: Option<i64>,
    ) -> laravel::Result<Option<(Draw, Track, Turn)>> {
        let clock_id = programme.clock_id;
        let steps = ClockStep::query()
            .filter(ClockStep::clock_id.eq(clock_id))
            .order_by(ClockStep::position.asc())
            .get()
            .await?;
        // It starts at the first step with each slot.
        let round = course.progress.round.as_ref().filter(|round| round.programme == *programme);
        let (mut step, mut played) = round.map_or((0, 0), |round| (round.step, round.played));
        // The step under way, then a whole round.
        for _ in 0..=steps.len() {
            // The clock may have lost steps since.
            let Some(ClockStep { playlist_id, count, mode, .. }) = steps.get(step).or(steps.first()) else { break };
            if step >= steps.len() {
                (step, played) = (0, 0);
            }
            if played < *count {
                let (playlist_id, mode) = (*playlist_id, *mode);
                let candidates = candidates(station, Pool::of(playlist_id, mode), at).await?;
                let is_empty = candidates.is_empty();
                let source = Source::Step { clock_id, playlist_id, mode };
                let coming = course.placed.iter().chain(&course.waiting);
                let spacing =
                    if source.is_random() { self.spacing(station, &candidates, at, coming).await? } else { None };
                if let Some((draw, track)) = self.draw(course, source, played, candidates, room, spacing).await? {
                    let round = Round { programme: programme.clone(), step, played: played + 1 };
                    return Ok(Some((draw, track, Turn { playlist_id, round })));
                }
                if room.is_some() && !is_empty {
                    // It keeps its turn.
                    return Ok(None);
                }
            }
            (step, played) = (step + 1, 0);
        }
        Ok(None)
    }

    /// The track of the next turn of this source: the one drawn before, or another. Nothing when none fits in the room.
    /// `played`: how many this step already played.
    async fn draw(
        &self,
        course: &mut Course,
        source: Source,
        played: i64,
        mut candidates: Vec<(i64, Candidate)>,
        room: Option<i64>,
        spacing: Option<Spacing>,
    ) -> laravel::Result<Option<(Draw, Track)>> {
        let fits = |track: &Track| room.is_none_or(|room| track.played_ms() <= room);
        let why = |track: &Track| Reason {
            heard_at: track.chosen_at,
            room: room.map(|room| room / 1000),
            ..Reason::new(source.rule())
        };
        if source.is_random() {
            for index in 0..course.waiting.len() {
                let draw = &course.waiting[index];
                let Some(id) = draw.track_id.filter(|_| draw.source == source) else { continue };
                let is_candidate = draw.is_by_hand() || candidates.iter().any(|(_, track)| track.track_id == id);
                let track = if is_candidate { Track::find(id).await? } else { None };
                if let Some(track) = track.filter(|track| self.is_playable(track) && fits(track)) {
                    let draw = course.waiting.remove(index);
                    course.placed.push(draw.clone());
                    return Ok(Some((draw, track)));
                }
            }
            // Those to come are as good as heard, the last one most recently.
            let to_come = course.placed.iter().chain(&course.waiting).filter_map(|draw| draw.track_id);
            let to_come: HashMap<_, _> = to_come.zip(i64::MAX / 2..).collect();
            for (_, track) in &mut candidates {
                let passed_over = self.passed_over.get(&track.track_id).copied();
                let to_come = to_come.get(&track.track_id).copied();
                track.chosen_at = track.chosen_at.max(passed_over).max(to_come);
            }
            let last_artist = course.progress.last_artist.as_deref();
            let picked = self.pick(candidates, None, last_artist, room, spacing.as_ref()).await?;
            let Some(Picked { track, eased, .. }) = picked else { return Ok(None) };
            let reason = Reason { eased, ..why(&track) };
            let draw = Draw { id: course.new_id(), source, place: track.id, track_id: Some(track.id), reason };
            course.placed.push(draw.clone());
            return Ok(Some((draw, track)));
        }
        let key = source.in_order();
        let mut cursor = match key {
            Some(key) => match course.cursors.get(&key) {
                Some(cursor) => *cursor,
                None => cursor(key.0, key.1).await?,
            },
            // From the last one that came out, each time the step begins.
            None => played - 1,
        };
        let mut waiting = course.waiting.clone();
        let mut placed = Vec::new();
        loop {
            let picked = self.pick(candidates.clone(), Some(cursor), None, None, None).await?;
            let Some(Picked { position, track, .. }) = picked else { return Ok(None) };
            cursor = position;
            let known = waiting.iter().position(|draw| draw.source == source && draw.place == track.id);
            let mut draw = match known {
                Some(index) => waiting.remove(index),
                None => {
                    let reason = why(&track);
                    Draw { id: course.new_id(), source, place: track.id, track_id: Some(track.id), reason }
                }
            };
            let Some(id) = draw.track_id else {
                // Someone removed it: the one after it.
                placed.push(draw);
                continue;
            };
            let other = if draw.is_by_hand() { Track::find(id).await? } else { None };
            let track = other.filter(|other| self.is_playable(other)).unwrap_or(track);
            draw.track_id = Some(track.id);
            if !fits(&track) {
                return Ok(None);
            }
            placed.push(draw.clone());
            course.placed.append(&mut placed);
            course.waiting = waiting;
            course.cursors.extend(key.map(|key| (key, cursor)));
            return Ok(Some((draw, track)));
        }
    }

    /// The one after this position, or one heard long ago that fits in the room.
    async fn pick(
        &self,
        mut candidates: Vec<(i64, Candidate)>,
        after: Option<i64>,
        last_artist: Option<&str>,
        room: Option<i64>,
        spacing: Option<&Spacing>,
    ) -> laravel::Result<Option<Picked>> {
        candidates.retain(|(_, track)| !self.is_left_out(track.track_id));
        for _ in 0..MAX_MISSING {
            let pick = match after {
                Some(last) => {
                    let next = candidates.iter().find(|(position, _)| *position > last).or(candidates.first());
                    next.map(|(_, track)| Pick { track_id: track.track_id, eased: None })
                }
                None => {
                    let tracks = candidates.iter().map(|(_, track)| track.clone()).collect();
                    shuffle(tracks, last_artist, room, spacing, fastrand::u64(..))
                }
            };
            let Some(Pick { track_id: id, eased }) = pick else { return Ok(None) };
            let position =
                candidates.iter().find(|(_, track)| track.track_id == id).map_or(0, |(position, _)| *position);
            candidates.retain(|(_, track)| track.track_id != id);
            let Some(mut track) = Track::find(id).await? else { continue };
            if self.media.join(&track.path).is_file() {
                return Ok(Some(Picked { position, track, eased }));
            }
            tracing::warn!(path = track.path, "track skipped: its file is gone");
            update!(track { missing: true }).await?;
        }
        Ok(None)
    }

    /// How an item of this duration starts over the one before it.
    fn mix(&self, ending: &Ending, seconds: f64, cut: bool) -> Mix {
        match &self.progress.ending {
            // It starts over all that is left of the other one.
            Some(last) if cut => Mix { seconds: last.tail().min(seconds - ending.tail()).max(0.), fade_in: false },
            Some(last) => last.mix(ending, seconds),
            None => Mix::default(),
        }
    }

    fn plan(&mut self, station: &Station, choice: Choice, cut: bool) -> Item {
        let (seconds, wait) = (choice.seconds(), choice.wait());
        let ending = choice.ending(station);
        let mix = self.mix(&ending, seconds, cut);
        let tail = ending.tail();
        let then = choice.after(self.progress.clone(), ending);
        let reason = Some(choice.reason());
        let Choice { track, turn, draw, guest, room, programme } = choice;
        let origin = Origin {
            interruption: guest.as_ref().map(|guest| guest.name.clone()),
            // What someone chose by hand says nothing about the playlist.
            playlist: turn
                .as_ref()
                .filter(|_| draw.as_ref().is_none_or(|draw| !draw.is_by_hand()))
                .map(|turn| turn.playlist_id),
            slot: turn.as_ref().and_then(|turn| turn.round.programme.slot).map(|(id, _)| id),
            clock: programme.as_ref().filter(|_| guest.is_none()).map(|programme| programme.clock_id),
            reason,
        };
        let bed = guest.as_ref().and_then(|guest| guest.bed.clone());
        let (starts_at, ends_at) = match (wait, track.played()) {
            (Some(wait), _) => (0., Some(wait)),
            (None, (starts_at, _)) if room.is_some() => (starts_at, Some(starts_at + seconds)),
            (None, played) => played,
        };
        self.count += 1;
        let number = self.count;
        let item = Item {
            path: self.media.join(&track.path),
            number,
            track_id: track.id,
            gain: track.gain(station),
            starts_at,
            ends_at,
            tail,
            mix,
            bed,
            silent: wait.is_some(),
            origin: serde_json::to_string(&origin).unwrap_or_default(),
            ..Item::default()
        };
        self.planned.push_back(Planned {
            number,
            track_id: track.id,
            // The next one starts before the end of this one.
            seconds: (seconds - tail).round() as i64,
            turn,
            draw,
            guest,
            programme,
            then,
            recorded: false,
        });
        if self.planned.len() > MAX_PLANNED {
            self.planned.pop_front();
        }
        if room.is_some() {
            // The file is not named.
            return Item { kind: Kind::Filler, title: FILLER_TITLE.into(), artist: Some(station.name.clone()), ..item };
        }
        Item { kind: track.category.kind(), title: track.title, artist: track.artist, ..item }
    }
}

/// Remember what goes on air, for the choices to come and for the next start.
async fn record(station_id: i64, Planned { track_id, turn, draw, guest, .. }: &Planned) -> laravel::Result<()> {
    if guest.as_ref().is_some_and(|guest| guest.wait.is_some()) {
        return Ok(());
    }
    let now = now();
    db::query!("UPDATE tracks SET chosen_at = {now} WHERE id = {track_id}").update().await?;
    if let Some(Guest { interruption_id, position: Some(position), .. }) = guest {
        db::query!("UPDATE interruptions SET cursor = {position} WHERE id = {interruption_id}").update().await?;
    }
    let (Some(Turn { round, .. }), Some(draw)) = (turn, draw) else { return Ok(()) };
    if let Some((clock_id, playlist_id)) = draw.source.in_order() {
        let place = draw.place;
        // Nothing when the clock is gone, or when the track left the playlist since.
        db::query!(
            "INSERT INTO clock_cursors (clock_id, playlist_id, position)
             SELECT clocks.id, playlist_id, position FROM playlist_tracks JOIN clocks ON clocks.id = {clock_id}
             WHERE playlist_id = {playlist_id} AND track_id = {place}
             ON CONFLICT (clock_id, playlist_id) DO UPDATE SET position = excluded.position"
        )
        .insert()
        .await?;
    }
    let round = db::Json(round.clone());
    db::query!("UPDATE stations SET round = {round} WHERE id = {station_id}").update().await?;
    Ok(())
}

/// Position of the last track this clock played in this playlist.
async fn cursor(clock_id: i64, playlist_id: i64) -> laravel::Result<i64> {
    let last =
        db::query!("SELECT position FROM clock_cursors WHERE clock_id = {clock_id} AND playlist_id = {playlist_id}");
    Ok(last.scalar::<i64>().await?.unwrap_or(-1))
}

/// Where to look for a track.
pub enum Pool {
    Playlist(i64),
    /// The same, the last one that came out first.
    Latest(i64),
    /// All those of the station.
    Category(Category),
}

/// What may start at this time in one of these, with its position.
impl Pool {
    fn of(playlist_id: i64, mode: StepMode) -> Self {
        if mode == StepMode::Latest { Self::Latest(playlist_id) } else { Self::Playlist(playlist_id) }
    }
}

pub async fn candidates(station: &Station, pool: Pool, at: i64) -> laravel::Result<Vec<(i64, Candidate)>> {
    #[derive(db::FromRow)]
    struct Row {
        id: i64,
        position: i64,
        title: String,
        artist: Option<String>,
        chosen_at: Option<i64>,
        category: Category,
        periods: db::Json<Vec<Period>>,
        duration_ms: i64,
        points: db::Json<Points>,
    }
    let is_latest = matches!(pool, Pool::Latest(_));
    let query = match pool {
        Pool::Playlist(id) => {
            db::query!(
                "SELECT tracks.id, position, title, artist, chosen_at, category, periods, duration_ms, points FROM tracks
                 JOIN playlist_tracks ON track_id = tracks.id AND playlist_id = {id}
                 WHERE NOT missing AND error IS NULL ORDER BY position"
            )
        }
        Pool::Latest(id) => {
            // An episode comes out when its feed says so, and any other file when it arrives here.
            db::query!(
                "SELECT tracks.id, 0 AS position, tracks.title, artist, chosen_at, category, periods, duration_ms, points FROM tracks
                 JOIN playlist_tracks ON playlist_tracks.track_id = tracks.id AND playlist_id = {id}
                 LEFT JOIN podcast_episodes ON podcast_episodes.track_id = tracks.id
                 WHERE NOT missing AND tracks.error IS NULL
                 ORDER BY coalesce(published_at, added_at) DESC, tracks.id DESC"
            )
        }
        Pool::Category(category) => {
            let id = station.id;
            db::query!(
                "SELECT id, 0 AS position, title, artist, chosen_at, category, periods, duration_ms, points FROM tracks
                 WHERE station_id = {id} AND category = {category} AND NOT missing AND error IS NULL"
            )
        }
    };
    let at = station.local(at);
    let rows = query.select_as::<Row>().await?;
    let allowed = rows.into_iter().filter(|row| !row.category.has_periods() || is_open(&row.periods, at));
    let candidate = |row: Row| Candidate {
        track_id: row.id,
        title: row.title,
        artist: row.artist,
        is_music: row.category == Category::Music,
        chosen_at: row.chosen_at,
        duration_ms: played_ms(&row.points, row.duration_ms),
    };
    // The first one that may play now is the last one that came out.
    let place = |(index, row): (usize, Row)| (if is_latest { index as i64 } else { row.position }, candidate(row));
    Ok(allowed.enumerate().map(place).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{Clock, Playlist, PlaylistTrack, Podcast, PodcastEpisode, Slot};
    use crate::testing::station;
    use StepMode::{Latest, Sequential, Shuffle};
    use fadrcast_schedule::Hours;
    use laravel::model::create;
    use laravel::testing::prelude::*;

    struct Music(PathBuf);

    impl Music {
        fn new(name: &str) -> Self {
            let folder = std::env::temp_dir().join(format!("fadrcast-autodj-{name}-{}", std::process::id()));
            std::fs::create_dir_all(&folder).unwrap();
            Self(folder)
        }

        /// Tracks of one minute.
        async fn tracks(&self, names: &[&str]) -> laravel::Result<Vec<i64>> {
            let mut ids = Vec::new();
            for name in names {
                std::fs::write(self.0.join(name), "")?;
                let track = create!(Track {
                    station_id: station().await?.id,
                    path: *name,
                    title: *name,
                    duration_ms: 60_000,
                    loudness: Some(-20.),
                    peak: Some(-10.),
                    size: 0,
                    modified_at: 0,
                    fingerprint: *name,
                    added_at: 0,
                });
                ids.push(track.await?.id);
            }
            Ok(ids)
        }
    }

    impl Drop for Music {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    async fn playlist(name: &str, tracks: &[i64]) -> laravel::Result<i64> {
        let station_id = station().await?.id;
        let id = create!(Playlist { station_id, name }).await?.id;
        for (position, track_id) in tracks.iter().enumerate() {
            create!(PlaylistTrack { playlist_id: id, track_id: *track_id, position: position as i64 }).await?;
        }
        Ok(id)
    }

    /// Steps are a playlist, a number of tracks and a mode.
    async fn clock(name: &str, steps: &[(i64, i64, StepMode)]) -> laravel::Result<i64> {
        let clock_id = create!(Clock { station_id: station().await?.id, name }).await?.id;
        for (position, (playlist_id, count, mode)) in steps.iter().enumerate() {
            let (playlist_id, count, mode) = (*playlist_id, *count, *mode);
            create!(ClockStep { clock_id, playlist_id, position: position as i64, count, mode }).await?;
        }
        Ok(clock_id)
    }

    /// The usual clock of the station plays only this playlist.
    async fn usual(name: &str, tracks: &[i64], mode: StepMode) -> laravel::Result<Station> {
        let clock_id = clock(name, &[(playlist(name, tracks).await?, 1, mode)]).await?;
        let mut station = station().await?;
        update!(station { clock_id }).await?;
        Ok(station)
    }

    impl Planner {
        /// What was chosen last goes on air.
        async fn go_on(&mut self) -> laravel::Result<Option<Item>> {
            self.next(self.planned.back().map(|planned| planned.number), false).await
        }

        /// What was chosen last never does.
        fn forget_planned(&mut self) {
            self.planned.pop_back();
        }
    }

    async fn titles(planner: &mut Planner, count: usize) -> laravel::Result<Vec<String>> {
        let mut titles = Vec::new();
        for _ in 0..count {
            titles.push(planner.go_on().await?.map_or_else(|| "nothing".into(), |item| item.title));
        }
        Ok(titles)
    }

    #[laravel::test(app = crate::testing::create)]
    async fn a_playlist_plays_in_order_and_skips_what_is_gone(_app: Application) -> laravel::Result<()> {
        let music = Music::new("order");
        let tracks = music.tracks(&["a", "b", "c"]).await?;
        let station = usual("In order", &tracks, Sequential).await?;
        let mut planner = Planner::new(station.id, music.0.clone());
        assert_eq!(titles(&mut planner, 4).await?, ["a", "b", "c", "a"]);
        std::fs::remove_file(music.0.join("b"))?;
        assert_eq!(titles(&mut planner, 2).await?, ["c", "a"]);
        assert!(Track::find_or_fail(tracks[1]).await?.missing);
        Ok(())
    }

    #[laravel::test(app = crate::testing::create)]
    async fn a_file_the_engine_cannot_open_gives_way(_app: Application) -> laravel::Result<()> {
        let music = Music::new("unreadable");
        let tracks = music.tracks(&["a", "b", "c"]).await?;
        let station = usual("In order", &tracks, Sequential).await?;
        let mut planner = Planner::new(station.id, music.0.clone());
        let a = planner.next(None, false).await?.expect("a");
        let b = planner.next(Some(a.number), false).await?.expect("b");
        planner.leave_out(b.number);
        let c = planner.next(Some(a.number), false).await?.expect("c");
        assert_eq!((&*b.title, &*c.title), ("b", "c"));
        assert_eq!(planner.next(Some(c.number), false).await?.expect("a").title, "a");
        planner.unreadable.clear();
        assert_eq!(planner.next(Some(c.number), false).await?.expect("a").title, "a");
        assert_eq!(Track::find_or_fail(tracks[1]).await?.error, None, "it may be back later");
        Ok(())
    }

    #[laravel::test(app = crate::testing::create)]
    async fn a_change_of_mind_leaves_no_trace(_app: Application) -> laravel::Result<()> {
        let music = Music::new("undo");
        let tracks = music.tracks(&["a", "b", "c"]).await?;
        let station = usual("In order", &tracks, Sequential).await?;
        let mut planner = Planner::new(station.id, music.0.clone());
        assert_eq!(titles(&mut planner, 2).await?, ["a", "b"]);
        planner.forget_planned();
        assert!(Track::find_or_fail(tracks[0]).await?.chosen_at.is_some());
        assert_eq!(Track::find_or_fail(tracks[1]).await?.chosen_at, None);
        assert_eq!(titles(&mut planner, 1).await?, ["b"], "b was never on air: it is still its turn");
        Ok(())
    }

    #[laravel::test(app = crate::testing::create)]
    async fn a_clock_plays_its_steps_round_after_round(_app: Application) -> laravel::Result<()> {
        let music = Music::new("round");
        let names = ["j1", "j2", "top1", "top2", "top3", "gold1", "gold2", "medium1", "medium2", "medium3"];
        let tracks = music.tracks(&names).await?;
        crate::library::sort(tracks[..2].to_vec(), Category::Jingle).await?;
        let jingles = playlist("Jingles", &tracks[..2]).await?;
        let top = playlist("Top", &tracks[2..5]).await?;
        let gold = playlist("Gold", &tracks[5..7]).await?;
        let medium = playlist("Medium", &tracks[7..]).await?;
        let steps = [(jingles, 1, Sequential), (top, 2, Shuffle), (gold, 1, Shuffle), (jingles, 1, Sequential)];
        let clock_id = clock("Day", &[&steps[..], &[(medium, 2, Sequential)]].concat()).await?;
        let mut station = station().await?;
        update!(station { clock_id }).await?;

        let mut planner = Planner::new(station.id, music.0.clone());
        let mut played = Vec::new();
        for index in 0..14 {
            // Every restart forgets the track that was ready, and nothing else.
            if index % 3 == 2 {
                planner = Planner::new(station.id, music.0.clone());
                planner.progress.last_artist = None;
            }
            let item = planner.go_on().await?.expect("something to play");
            planner.go_on().await?;
            planner.forget_planned();
            played.push(item.title);
        }
        let playlists: Vec<_> = played.iter().map(|title| title.trim_end_matches(char::is_numeric)).collect();
        let round = ["j", "top", "top", "gold", "j", "medium", "medium"];
        assert_eq!(playlists, [round, round].concat(), "{played:?}");
        assert_eq!([&played[0], &played[4], &played[7], &played[11]], ["j1", "j2", "j1", "j2"]);
        assert_eq!([&played[5], &played[6], &played[12], &played[13]], ["medium1", "medium2", "medium3", "medium1"]);
        Ok(())
    }

    #[laravel::test(app = crate::testing::create)]
    async fn an_empty_step_is_skipped_and_an_empty_clock_plays_the_library(_app: Application) -> laravel::Result<()> {
        let music = Music::new("empty");
        let tracks = music.tracks(&["song", "other"]).await?;
        let (nothing, song) = (playlist("Nothing", &[]).await?, playlist("Song", &tracks[..1]).await?);
        let useful = clock("Useful", &[(nothing, 3, Sequential), (song, 1, Shuffle), (nothing, 1, Shuffle)]).await?;
        let mut station = station().await?;
        update!(station { clock_id: useful }).await?;
        let mut planner = Planner::new(station.id, music.0.clone());
        assert_eq!(titles(&mut planner, 3).await?, ["song"; 3]);

        for steps in [&[(nothing, 2, Sequential), (nothing, 1, Shuffle)][..], &[]] {
            let empty = clock(&format!("Empty {}", steps.len()), steps).await?;
            update!(station { clock_id: empty }).await?;
            db::query!("UPDATE tracks SET chosen_at = NULL WHERE title = 'other'").update().await?;
            planner.forget_planned();
            assert_eq!(titles(&mut planner, 1).await?, ["other"], "it is in no playlist");
        }
        Ok(())
    }

    #[laravel::test(app = crate::testing::create)]
    async fn a_clock_starts_at_its_first_step_with_each_slot(_app: Application) -> laravel::Result<()> {
        let music = Music::new("schedule");
        let tracks = music.tracks(&["usual", "first", "second"]).await?;
        let mut station = usual("Usual", &tracks[..1], Shuffle).await?;
        update!(station { crossfade: 0. }).await?;
        let first = playlist("First", &tracks[1..2]).await?;
        let second = playlist("Second", &tracks[2..]).await?;
        let morning = clock("Morning", &[(first, 1, Shuffle), (second, 2, Shuffle)]).await?;
        // The slot starts a minute from now: during the first track, which lasts a minute.
        let minute = i64::from(station.local_minute(now() + 60));
        let mut slot = create!(Slot {
            station_id: station.id,
            clock_id: morning,
            days: vec![(minute / 1440) as u8],
            starts_at: minute % 1440,
            ends_at: (minute + 60) % 1440,
        })
        .await?;
        let mut planner = Planner::new(station.id, music.0.clone());
        let item = planner.go_on().await?.expect("something to play");
        assert_eq!((item.title.as_str(), Origin::parse(&item.origin).slot), ("usual", None));
        let item = planner.go_on().await?.expect("something to play");
        assert_eq!((item.title.as_str(), Origin::parse(&item.origin).slot), ("first", Some(slot.id)));
        assert_eq!(titles(&mut planner, 1).await?, ["second"]);

        // The same clock, in another slot: from the start again.
        update!(slot { starts_at: (slot.starts_at + 1) % 1440 }).await?;
        planner.forget_planned();
        planner.progress.ends_at = now() + 120;
        assert_eq!(titles(&mut planner, 1).await?, ["first"]);
        Ok(())
    }

    #[laravel::test(app = crate::testing::create)]
    async fn tracks_start_where_the_previous_one_lets_them(_app: Application) -> laravel::Result<()> {
        let music = Music::new("points");
        let tracks = music.tracks(&["plain", "suggested", "chosen", "jingle", "last"]).await?;
        let set = async |index: usize, points: Points, by_hand: Vec<Point>| -> laravel::Result<()> {
            let mut track = Track::find_or_fail(tracks[index]).await?;
            update!(track { points, points_by_hand: by_hand }).await?;
            Ok(())
        };
        let points = |start, next, end| Points { start, intro: None, next, end };
        set(1, points(Some(1000), Some(50_000), Some(58_000)), vec![]).await?;
        set(2, points(None, Some(57_500), None), vec![Point::Next]).await?;
        crate::library::sort(vec![tracks[3]], Category::Jingle).await?;
        let mut jingle = Track::find_or_fail(tracks[3]).await?;
        update!(jingle { duration_ms: 2000 }).await?;
        let mut station = usual("In order", &tracks, Sequential).await?;
        update!(station { crossfade: 4. }).await?;
        let mut planner = Planner::new(station.id, music.0.clone());
        let mut played = Vec::new();
        for _ in 0..6 {
            let item = planner.go_on().await?.expect("something to play");
            played.push((item.starts_at, item.ends_at, item.tail, item.mix.seconds, item.mix.fade_in));
        }
        assert_eq!(
            played,
            [
                (0., None, 4., 0., false),
                (1., Some(58.), 8., 4., true),
                (0., None, 2.5, 8., false),
                (0., None, 0., 2., false),
                (0., None, 4., 0., false),
                (0., None, 4., 4., true),
            ],
            "the point chosen by hand holds for a jingle too, but not longer than it"
        );
        Ok(())
    }

    /// Ten o'clock, one of the days to come, where something starts on time every day.
    async fn at_ten(on_time: bool) -> laravel::Result<i64> {
        let mut station = station().await?;
        update!(station { timezone: "UTC", name: "Radio Test" }).await?;
        create!(Interruption {
            station_id: station.id,
            name: "News",
            days: db::Json((0..7).collect::<Vec<u8>>()),
            starts_at: 600,
            on_time,
        })
        .await?;
        Ok(now() / 86_400 * 86_400 + 2 * 86_400 + 36_000)
    }

    async fn last(id: i64, seconds: i64, category: Category) -> laravel::Result<()> {
        let mut track = Track::find_or_fail(id).await?;
        update!(track { duration_ms: seconds * 1000, category }).await
    }

    impl Planner {
        /// What starts at this time.
        async fn from(&mut self, at: i64) -> laravel::Result<Item> {
            self.progress.ends_at = at;
            Ok(self.next(None, false).await?.expect("something to play"))
        }
    }

    #[laravel::test(app = crate::testing::create)]
    async fn a_filler_takes_the_place_of_what_would_be_cut_at_once(_app: Application) -> laravel::Result<()> {
        let music = Music::new("filler");
        let ids = music.tracks(&["short", "long", "filler", "brief"]).await?;
        last(ids[1], 300, Category::Music).await?;
        last(ids[2], 200, Category::Filler).await?;
        last(ids[3], 20, Category::Filler).await?;
        let ten = at_ten(true).await?;
        let mut planner = Planner::new(1, music.0.clone());

        let item = planner.from(ten - 50).await?;
        assert_eq!((item.kind, item.track_id), (Kind::Filler, ids[2]), "the one that lasts long enough");
        assert_eq!((item.title.as_str(), item.artist.as_deref()), (FILLER_TITLE, Some("Radio Test")));
        assert_eq!((item.ends_at, item.tail), (Some(60.), 0.), "it does not go on for ever if nothing comes");
        assert_eq!(planner.from(ten - 2).await?.kind, Kind::Filler);

        for _ in 0..10 {
            assert_eq!(planner.from(ten - 90).await?.title, "short", "it has the time to end");
            assert_eq!(planner.from(ten).await?.kind, Kind::Music, "nothing comes soon");
        }
        let mut long = false;
        for _ in 0..50 {
            planner.drawn.clear();
            let item = planner.from(ten - 120).await?;
            assert_eq!(item.kind, Kind::Music);
            long |= item.title == "long";
        }
        assert!(long, "two minutes are enough for any track");

        // Heard last, it would come back before each interruption.
        db::query!("UPDATE tracks SET chosen_at = 5 WHERE title = 'short'").update().await?;
        planner.drawn.clear();
        assert_eq!(planner.from(ten - 90).await?.kind, Kind::Filler);

        // Someone skips a track that had minutes to play.
        planner.progress.ends_at = ten - 50;
        assert_eq!(planner.next(None, true).await?.expect("a track").kind, Kind::Music);

        db::query!("UPDATE interruptions SET on_time = 0").update().await?;
        assert_eq!(planner.from(ten - 50).await?.kind, Kind::Music, "it waits for the end of the track");
        let slot = clock("Morning", &[]).await?;
        let days = db::Json((0..7).collect::<Vec<u8>>());
        create!(Slot { station_id: 1, clock_id: slot, days, starts_at: 600, ends_at: 660, on_time: true }).await?;
        assert_eq!(planner.from(ten - 50).await?.kind, Kind::Filler, "a slot cuts as well");

        db::query!("UPDATE tracks SET category = 'jingle' WHERE category = 'filler'").update().await?;
        assert_eq!(planner.from(ten - 50).await?.kind, Kind::Music, "as before, without any filler");
        Ok(())
    }

    #[laravel::test(app = crate::testing::create)]
    async fn a_filler_takes_no_turn_of_the_clock(_app: Application) -> laravel::Result<()> {
        let music = Music::new("filler-turn");
        let ids = music.tracks(&["a", "b", "filler"]).await?;
        last(ids[0], 300, Category::Music).await?;
        last(ids[2], 200, Category::Filler).await?;
        usual("Day", &ids[..2], Sequential).await?;
        let ten = at_ten(true).await?;
        let mut planner = Planner::new(1, music.0.clone());
        let filler = planner.from(ten - 70).await?;
        assert_eq!(filler.kind, Kind::Filler, "the next one in order does not jump the queue");
        let item = planner.next(Some(filler.number), false).await?.expect("a track");
        assert_eq!((item.title.as_str(), item.mix), ("a", Mix::default()));
        let item = planner.next(Some(filler.number), true).await?.expect("a track");
        assert_eq!(item.mix, Mix::default(), "it faded out before, and does not play under the next one");
        assert_eq!(titles(&mut planner, 2).await?, ["b", "a"]);
        Ok(())
    }

    #[laravel::test(app = crate::testing::create)]
    async fn an_ad_never_passes_for_music(_app: Application) -> laravel::Result<()> {
        let music = Music::new("ads");
        let tracks = music.tracks(&["ad", "podcast", "jingle", "song"]).await?;
        for (id, category) in tracks.iter().zip([Category::Ad, Category::Podcast, Category::Jingle]) {
            crate::library::sort(vec![*id], category).await?;
        }
        let mut planner = Planner::new(station().await?.id, music.0.clone());
        assert_eq!(titles(&mut planner, 3).await?, ["song"; 3], "nothing is scheduled: only music");
        usual("Ads", &tracks[..1], Shuffle).await?;
        planner.forget_planned();
        assert_eq!(planner.go_on().await?.expect("the ad").kind, Kind::Ad);
        Ok(())
    }

    #[laravel::test(app = crate::testing::create)]
    async fn an_ad_waits_for_its_period(_app: Application) -> laravel::Result<()> {
        let music = Music::new("periods");
        let tracks = music.tracks(&["over", "morning", "always", "song"]).await?;
        let mut station = station().await?;
        update!(station { timezone: "Europe/Paris" }).await?;
        let over = Period { ends_on: Some("2026-03-28".parse().unwrap()), ..Period::default() };
        let hours = vec![Hours { starts_at: 7 * 60, ends_at: 9 * 60 }];
        let morning = Period { days: vec![0, 1, 2, 3, 4], hours, ..Period::default() };
        for (id, periods) in [(tracks[0], vec![over]), (tracks[1], vec![morning]), (tracks[2], vec![])] {
            let mut track = Track::find_or_fail(id).await?;
            update!(track { category: Category::Ad, periods }).await?;
        }
        let ads = playlist("Ads", &tracks[..3]).await?;
        let allowed = async |at| -> laravel::Result<Vec<i64>> {
            let candidates = candidates(&station, Pool::Playlist(ads), at).await?;
            Ok(candidates.into_iter().map(|(_, track)| track.track_id).collect())
        };
        // In Paris, clocks go from 2:00 to 3:00 on Sunday 29 March 2026: 8:30 is one hour earlier in UTC on Monday.
        const FRIDAY: i64 = 1_774_596_600;
        assert_eq!(allowed(FRIDAY).await?, tracks[..3], "Friday 27 at 8:30");
        assert_eq!(allowed(FRIDAY + 86_400).await?, [tracks[0], tracks[2]], "Saturday 28");
        assert_eq!(allowed(FRIDAY + 3 * 86_400 - 3600).await?, [tracks[1], tracks[2]], "Monday 30 at 8:30");
        assert_eq!(allowed(FRIDAY + 3 * 86_400).await?, [tracks[2]], "Monday 30 at 9:30");
        Ok(())
    }

    #[laravel::test(app = crate::testing::create)]
    async fn the_last_episode_plays_each_time(_app: Application) -> laravel::Result<()> {
        let music = Music::new("latest");
        let tracks = music.tracks(&["new", "old", "over", "song", "newer"]).await?;
        let mut station = station().await?;
        let podcast = create!(Podcast { station_id: station.id, url: "https://a.b/c", title: "Talk" }).await?;
        // The dates of the episodes count, not those of the files.
        for (id, published_at) in [(tracks[0], 300), (tracks[1], 200), (tracks[2], 400), (tracks[4], 500)] {
            let mut track = Track::find_or_fail(id).await?;
            update!(track { category: Category::Podcast, added_at: 1000 - published_at }).await?;
            let guid = track.title.clone();
            let (podcast_id, track_id, url) = (podcast.id, id, "");
            create!(PodcastEpisode { podcast_id, track_id, guid: guid.clone(), url, title: guid, published_at })
                .await?;
        }
        let mut over = Track::find_or_fail(tracks[2]).await?;
        let period = Period { ends_on: Some("2026-01-01".parse().unwrap()), ..Period::default() };
        update!(over { periods: vec![period] }).await?;
        let talks = playlist("Talks", &tracks[..3]).await?;
        let songs = playlist("Songs", &tracks[3..4]).await?;
        let clock_id = clock("Day", &[(talks, 2, Latest), (songs, 1, Shuffle)]).await?;
        update!(station { clock_id }).await?;
        let mut planner = Planner::new(station.id, music.0.clone());
        assert_eq!(titles(&mut planner, 6).await?, ["new", "old", "song", "new", "old", "song"]);
        assert_eq!(planner.names().await?, ["song", "new", "old"]);

        create!(PlaylistTrack { playlist_id: talks, track_id: tracks[4], position: 9 }).await?;
        assert_eq!(planner.names().await?, ["song", "newer", "new"], "the one that just came out");
        let id = planner.id(1).await?;
        assert_eq!(planner.change(Change::Remove(id), now()), Some(false));
        assert_eq!(planner.names().await?[..2], ["song", "new"], "the one before it takes its place");
        Ok(())
    }

    impl Planner {
        /// The list, as `title` or `title!` when it is cut, with the seconds from this time.
        async fn list(&mut self, now: i64) -> laravel::Result<Vec<(String, i64)>> {
            let list = self.look_ahead(now, false).await?;
            for pair in list.windows(2).filter(|pair| pair[0].kind != "clock") {
                assert_eq!(pair[0].ends_at, pair[1].at, "one starts where the one before it ends");
            }
            assert!(list.iter().all(|each| each.ends_at.is_some() != (each.kind == "clock")));
            let line = |each: Upcoming| {
                let mark = if each.is_cut { "!" } else { "" };
                (each.title + mark, each.at.unwrap_or_default() - now)
            };
            Ok(list.into_iter().map(line).collect())
        }

        async fn names(&mut self) -> laravel::Result<Vec<String>> {
            Ok(self.look_ahead(now(), false).await?.into_iter().map(|each| each.title).collect())
        }

        async fn id(&mut self, index: usize) -> laravel::Result<u64> {
            Ok(self.look_ahead(now(), false).await?[index].id.expect("a turn"))
        }
    }

    #[laravel::test(app = crate::testing::create)]
    async fn what_is_announced_is_what_plays(_app: Application) -> laravel::Result<()> {
        let music = Music::new("announced");
        let names: Vec<_> = (0..12).map(|index| format!("song {index}")).collect();
        let names: Vec<_> = names.iter().map(String::as_str).collect();
        let songs = music.tracks(&names).await?;
        let jingles = music.tracks(&["jingle 1", "jingle 2"]).await?;
        crate::library::sort(jingles.clone(), Category::Jingle).await?;
        let steps =
            [(playlist("Jingles", &jingles).await?, 1, Sequential), (playlist("Songs", &songs).await?, 2, Shuffle)];
        let clock_id = clock("Day", &steps).await?;
        let mut station = station().await?;
        update!(station { clock_id, crossfade: 0. }).await?;
        let mut planner = Planner::new(station.id, music.0.clone());
        assert_eq!(planner.names().await?, [""; 0], "the engine has nothing yet");
        let mut announced: Vec<String> = Vec::new();
        for index in 0..20 {
            let title = planner.go_on().await?.expect("something to play").title;
            let list = planner.names().await?;
            assert_eq!(list.len(), AHEAD);
            assert_eq!(list[0], title);
            assert_eq!(planner.names().await?.last(), list.last(), "looking twice changes nothing");
            if index > 0 {
                assert_eq!(announced[1..], list[..AHEAD - 1]);
            }
            announced = list;
        }
        Ok(())
    }

    #[laravel::test(app = crate::testing::create)]
    async fn someone_changes_a_playlist_that_plays_in_order(_app: Application) -> laravel::Result<()> {
        let music = Music::new("change-order");
        let tracks = music.tracks(&["a", "b", "c", "d", "e", "other"]).await?;
        let station = usual("In order", &tracks[..5], Sequential).await?;
        let mut planner = Planner::new(station.id, music.0.clone());
        planner.go_on().await?;
        planner.go_on().await?;
        assert_eq!(planner.names().await?, ["b", "c", "d"]);
        let id = planner.id(1).await?;
        assert_eq!(planner.change(Change::Remove(id), now()), Some(false), "the engine has the right one");
        assert_eq!(planner.change(Change::Remove(id), now()), None, "it is gone");
        assert_eq!(planner.names().await?, ["b", "d", "e"]);
        let (first, second) = (planner.id(0).await?, planner.id(1).await?);
        assert_eq!(planner.change(Change::Replace { id: second, track_id: tracks[5] }, now()), Some(false));
        assert_eq!(planner.change(Change::Remove(first), now()), Some(true));
        assert_eq!(planner.names().await?, ["other", "e", "a"]);
        let list = planner.look_ahead(now(), false).await?;
        assert_eq!((list[0].by_hand, list[0].playlist.as_deref()), (true, None));
        assert_eq!((list[1].by_hand, list[1].playlist.as_deref()), (false, Some("In order")));

        planner.forget_planned();
        let item = planner.go_on().await?.expect("a track");
        assert_eq!((item.title.as_str(), Origin::parse(&item.origin).playlist), ("other", None));
        assert_eq!(titles(&mut planner, 4).await?, ["e", "a", "b", "c"], "what was removed comes back in its turn");
        Ok(())
    }

    #[laravel::test(app = crate::testing::create)]
    async fn someone_changes_what_plays_at_random(_app: Application) -> laravel::Result<()> {
        let music = Music::new("change-random");
        let tracks = music.tracks(&["1", "2", "3", "4", "5", "6", "7", "8", "9", "jingle"]).await?;
        crate::library::sort(tracks[9..].to_vec(), Category::Jingle).await?;
        let mut planner = Planner::new(station().await?.id, music.0.clone());
        planner.go_on().await?;
        planner.go_on().await?;
        let before = planner.names().await?;
        let id = planner.id(1).await?;
        planner.change(Change::Remove(id), now());
        let after = planner.names().await?;
        assert_eq!([&after[0], &after[1]], [&before[0], &before[2]], "the others move up");
        assert_ne!(after[2], before[1]);
        let id = planner.id(1).await?;
        planner.change(Change::Replace { id, track_id: tracks[9] }, now());
        assert_eq!(planner.names().await?, [after[0].as_str(), "jingle", after[2].as_str()]);
        // A file that is gone meanwhile leaves its turn.
        std::fs::remove_file(music.0.join("jingle"))?;
        assert_eq!(planner.names().await?[..2], [after[0].clone(), after[2].clone()]);

        let before = planner.names().await?;
        assert_eq!(planner.change(Change::Redraw, now()), Some(true));
        planner.forget_planned();
        planner.go_on().await?;
        let after = planner.names().await?;
        assert!(!before.contains(&after[0]), "{before:?} then {after:?}");
        Ok(())
    }

    #[laravel::test(app = crate::testing::create)]
    async fn interruptions_and_slots_are_announced(_app: Application) -> laravel::Result<()> {
        let music = Music::new("announced-times");
        let tracks = music.tracks(&["song", "news", "filler", "morning"]).await?;
        last(tracks[1], 90, Category::Podcast).await?;
        last(tracks[2], 200, Category::Jingle).await?;
        usual("Day", &tracks[..1], Shuffle).await?;
        let ten = at_ten(true).await?;
        db::query!("UPDATE stations SET crossfade = 0").update().await?;
        let news = tracks[1];
        db::query!("UPDATE interruptions SET track_id = {news}").update().await?;
        let mut planner = Planner::new(1, music.0.clone());
        planner.programme = Some(station().await?.programme(ten).await?);

        planner.from(ten - 80).await?;
        let line = |title: &str, at| (title.to_owned(), at);
        let list = planner.list(ten - 100).await?;
        assert_eq!(list, [line("song", 20), line("song!", 80), line("News", 100), line("song", 190)]);
        assert!(planner.look_ahead(ten - 100, false).await?[2].on_time);
        // What cuts the last one is there too.
        planner.from(ten - 140).await?;
        let list = planner.list(ten - 160).await?;
        assert_eq!(list, [line("song", 20), line("song", 80), line("song!", 140), line("News", 160)]);
        planner.from(ten - 80).await?;

        // It waits for the end of the track.
        db::query!("UPDATE interruptions SET on_time = 0").update().await?;
        let list = planner.list(ten - 100).await?;
        assert_eq!(list, [line("song", 20), line("song", 80), line("News", 140), line("song", 230)]);

        // Nothing to play: it does not happen.
        db::query!("UPDATE tracks SET missing = 1 WHERE id = {news}").update().await?;
        assert_eq!(planner.list(ten - 100).await?, [line("song", 20), line("song", 80), line("song", 140)]);

        db::query!("UPDATE tracks SET category = 'filler' WHERE title = 'filler'").update().await?;
        db::query!("UPDATE tracks SET missing = 0 WHERE id = {news}").update().await?;
        db::query!("UPDATE interruptions SET on_time = 1").update().await?;
        let list = planner.list(ten - 100).await?;
        let expected = [("song", 20), ("La suite arrive…!", 80), ("News", 100), ("song", 190), ("song", 250)];
        assert_eq!(list, expected.map(|(title, at)| line(title, at)));

        // A slot takes the place of the interruption.
        db::query!("UPDATE interruptions SET active = 0").update().await?;
        let morning = clock("Morning", &[(playlist("Second", &tracks[3..]).await?, 1, Shuffle)]).await?;
        let days = db::Json((0..7).collect::<Vec<u8>>());
        create!(Slot { station_id: 1, clock_id: morning, days, starts_at: 600, ends_at: 660, on_time: true }).await?;
        let list = planner.list(ten - 100).await?;
        let expected = [("song", 20), ("La suite arrive…!", 80), ("Morning", 100), ("morning", 100), ("morning", 160)];
        assert_eq!(list, expected.map(|(title, at)| line(title, at)));

        // Nobody knows when a live ends.
        let live = planner.look_ahead(ten - 100, true).await?;
        assert_eq!(live.len(), AHEAD);
        assert!(live.iter().all(|each| each.at.is_none() && each.id.is_some()));
        Ok(())
    }

    #[laravel::test(app = crate::testing::create)]
    async fn what_someone_chose_waits_for_its_turn(_app: Application) -> laravel::Result<()> {
        let music = Music::new("kept");
        let tracks = music.tracks(&["a", "b", "c", "long", "filler"]).await?;
        last(tracks[3], 300, Category::Music).await?;
        last(tracks[4], 200, Category::Filler).await?;
        usual("Day", &tracks[..3], Sequential).await?;
        db::query!("UPDATE stations SET crossfade = 0").update().await?;
        let ten = at_ten(true).await?;
        let news = tracks[0];
        db::query!("UPDATE interruptions SET track_id = {news}").update().await?;
        let mut planner = Planner::new(1, music.0.clone());
        planner.from(ten - 130).await?;
        let id = planner.look_ahead(ten - 140, false).await?[1].id.expect("b");
        planner.change(Change::Replace { id, track_id: tracks[3] }, now());
        let list = planner.list(ten - 140).await?;
        let titles: Vec<_> = list.iter().map(|(title, _)| title.as_str()).collect();
        assert_eq!(titles, ["a", "La suite arrive…!", "News", "long", "c"], "it does not fit before ten");
        Ok(())
    }

    #[laravel::test(app = crate::testing::create)]
    async fn a_short_playlist_at_random_does_not_repeat_itself(_app: Application) -> laravel::Result<()> {
        let music = Music::new("alternate");
        let tracks = music.tracks(&["a", "b"]).await?;
        let station = usual("Two", &tracks, Shuffle).await?;
        let mut planner = Planner::new(station.id, music.0.clone());
        planner.go_on().await?;
        for _ in 0..8 {
            let on_air = planner.planned.back().expect("a track").track_id;
            planner.go_on().await?;
            let mut list = planner.names().await?;
            list.insert(0, if on_air == tracks[0] { "a" } else { "b" }.into());
            assert!(list.windows(2).all(|pair| pair[0] != pair[1]), "{list:?}");
        }
        Ok(())
    }

    /// Who made these, and how many minutes ago they went on air.
    async fn heard(tracks: &[i64], artist: Option<&str>, ago: Option<i64>) -> laravel::Result<()> {
        let chosen_at = ago.map(|minutes| now() - minutes * 60);
        for id in tracks {
            db::query!("UPDATE tracks SET artist = {artist}, chosen_at = {chosen_at} WHERE id = {id}").update().await?;
        }
        Ok(())
    }

    #[laravel::test(app = crate::testing::create)]
    async fn an_artist_stays_away_as_long_as_the_station_asks(_app: Application) -> laravel::Result<()> {
        let music = Music::new("artist-gap");
        let tracks = music.tracks(&["elsewhere", "x1", "x2", "x3", "y", "z", "none 1", "none 2"]).await?;
        heard(&tracks[..1], Some("X"), Some(10)).await?;
        heard(&tracks[1..4], Some("x"), None).await?;
        heard(&tracks[4..5], Some("Y"), Some(200)).await?;
        heard(&tracks[5..6], Some("Z"), Some(200)).await?;
        heard(&tracks[6..], None, Some(200)).await?;
        let mut station = usual("Songs", &tracks[1..], Shuffle).await?;
        update!(station { artist_gap: 60 }).await?;

        // Those of X were never heard, but another one was ten minutes ago, out of this playlist.
        let mut planner = Planner::new(station.id, music.0.clone());
        let first = planner.go_on().await?.expect("a song").title;
        let mut names = planner.names().await?;
        assert_eq!(names[0], first);
        names.sort();
        names.dedup();
        assert_eq!(names.len(), AHEAD, "{names:?}");
        assert!(names.iter().all(|name| !name.starts_with('x')), "{names:?}");

        // What was drawn follows the new rule, except what someone chose.
        let id = planner.id(1).await?;
        assert_eq!(planner.change(Change::Replace { id, track_id: tracks[0] }, now()), Some(false));
        update!(station { artist_gap: 0 }).await?;
        planner.forget_planned();
        let first = planner.next(None, false).await?.expect("a song").title;
        assert_eq!(first, "elsewhere", "the others are drawn again after it");
        assert!(planner.names().await?[1].starts_with('x'), "nobody heard them yet");
        Ok(())
    }

    #[laravel::test(app = crate::testing::create)]
    async fn a_title_stays_away_until_there_is_nothing_else(_app: Application) -> laravel::Result<()> {
        let music = Music::new("title-gap");
        let tracks = music.tracks(&["a", "b", "c", "d"]).await?;
        for (index, minutes) in [70, 50, 40, 20].into_iter().enumerate() {
            heard(&tracks[index..=index], None, Some(minutes)).await?;
        }
        let mut station = usual("Songs", &tracks, Shuffle).await?;
        update!(station { title_gap: 60 }).await?;
        let mut planner = Planner::new(station.id, music.0.clone());
        planner.go_on().await?;
        assert_eq!(planner.names().await?, ["a", "b", "c"], "then those heard longest ago, without a silence");
        Ok(())
    }

    #[laravel::test(app = crate::testing::create)]
    async fn an_interruption_minds_the_gaps(_app: Application) -> laravel::Result<()> {
        let music = Music::new("interruption-gap");
        let tracks = music.tracks(&["x1", "x2", "y", "elsewhere"]).await?;
        heard(&tracks[..2], Some("X"), None).await?;
        heard(&tracks[2..3], Some("Y"), Some(200)).await?;
        heard(&tracks[3..], Some("X"), Some(10)).await?;
        let mut station = usual("Songs", &tracks[3..], Sequential).await?;
        update!(station { artist_gap: 60 }).await?;
        let playlist_id = playlist("Hits", &tracks[..3]).await?;
        let interruption = create!(Interruption {
            station_id: station.id,
            name: "Hits",
            days: db::Json(vec![0]),
            starts_at: 600,
            playlist_id,
            count: 2,
        })
        .await?;
        let planner = Planner::new(station.id, music.0.clone());
        let files = planner.files(&station, &interruption, now()).await?;
        assert_eq!(files[0].0, tracks[2], "nobody heard Y for three hours");
        assert_eq!(files.len(), 2, "then the gap gives way");
        Ok(())
    }

    #[laravel::test(app = crate::testing::create)]
    async fn each_choice_has_a_reason(_app: Application) -> laravel::Result<()> {
        let music = Music::new("reasons");
        let tracks = music.tracks(&["a", "b"]).await?;
        let why = |item: Option<Item>| Origin::parse(&item.expect("a track").origin).reason.expect("a reason");
        let mut station = station().await?;
        let mut planner = Planner::new(1, music.0.clone());
        assert_eq!(why(planner.go_on().await?), Reason::new(Rule::Shuffle), "all the music, never heard");

        // An empty clock changes nothing, and is named.
        let clock_id = clock("Empty", &[]).await?;
        update!(station { clock_id }).await?;
        let item = planner.go_on().await?.expect("a track");
        assert_eq!(Origin::parse(&item.origin).clock, Some(clock_id));
        assert_eq!(why(Some(item)).step, None);

        let mut station = usual("Songs", &tracks[..1], StepMode::Shuffle).await?;
        update!(station { artist_gap: 0, title_gap: 60 }).await?;
        heard(&tracks[..1], None, Some(30)).await?;
        let mut planner = Planner::new(1, music.0.clone());
        let reason = why(planner.go_on().await?);
        assert_eq!((reason.rule, reason.step, reason.room), (Rule::Shuffle, Some(1), None));
        assert_eq!(reason.eased, Some(Eased { artist: None, title: Some(1800) }));
        assert!(reason.heard_at.is_some_and(|at| (now() - at - 1800).abs() < 5));

        planner.look_ahead(now(), false).await?;
        let id = planner.drawn.last().expect("one to come").id;
        planner.change(Change::Replace { id, track_id: tracks[1] }, now());
        let mut rules = Vec::new();
        for _ in 0..4 {
            rules.push(why(planner.go_on().await?).rule);
        }
        assert!(rules.contains(&Rule::Hand), "{rules:?}");
        Ok(())
    }

    #[laravel::test(app = crate::testing::create)]
    async fn what_a_live_interrupts_goes_on_after_it(_app: Application) -> laravel::Result<()> {
        let music = Music::new("after-live");
        let tracks = music.tracks(&["a", "b", "c", "d", "e"]).await?;
        let station = usual("In order", &tracks, Sequential).await?;
        let mut planner = Planner::new(station.id, music.0.clone());
        planner.go_on().await?;
        planner.go_on().await?;
        let now = now();
        let before = planner.list(now).await?;
        assert!(before[0].1 > 20, "{before:?}");
        planner.pause(now + 10);
        // Each minute of the live asks this.
        planner.is_outdated().await?;
        planner.resume(now + 3610);
        let after = planner.list(now + 3610).await?;
        let shorter: Vec<_> = before.into_iter().map(|(title, at)| (title, at - 10)).collect();
        assert_eq!(after, shorter);
        Ok(())
    }

    #[laravel::test(app = crate::testing::create)]
    async fn an_empty_library_has_nothing_to_play(_app: Application) -> laravel::Result<()> {
        assert_eq!(Planner::new(station().await?.id, "/nowhere".into()).next(None, false).await?, None);
        Ok(())
    }
}
