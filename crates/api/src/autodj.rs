// SPDX-License-Identifier: AGPL-3.0-only
//! Chooses what goes on air: the schedule and its clocks, one track ahead.

use crate::audience::now;
use crate::http::now::Next;
use crate::interruptions;
use crate::models::{
    Category, ClockStep, Dj, Interruption, Point, Programme, Round, Station, StepMode, Track, played_ms,
};
use fadrcast_engine::{Bed, Item, Kind, Mix, Program};
use fadrcast_library::Points;
use fadrcast_schedule::{Candidate, Period, fill, is_open, shuffle};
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
}

/// The engine calls it from its own tasks, where the database is out of reach: it passes messages.
pub struct AutoDj {
    outbox: mpsc::Sender<Request>,
    pub inbox: tokio::sync::Mutex<mpsc::Receiver<Request>>,
    /// The last person allowed to go live.
    pub dj: Mutex<Option<Dj>>,
    /// What comes after the item on air.
    planned: Mutex<Option<Next>>,
}

impl Default for AutoDj {
    fn default() -> Self {
        let (outbox, inbox) = mpsc::channel(32);
        Self { outbox, inbox: inbox.into(), dj: Mutex::default(), planned: Mutex::default() }
    }
}

impl AutoDj {
    /// Take a change into account from the next track on.
    pub fn refresh(&self) {
        // When the queue is full, nobody is on air or a refresh is already waiting.
        let _ = self.outbox.try_send(Request::Refresh);
    }

    pub fn planned(&self) -> Option<Next> {
        self.planned.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).clone()
    }

    pub fn set_planned(&self, item: Option<&Item>) {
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

/// What a clock plays next.
struct Turn {
    playlist_id: i64,
    mode: StepMode,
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
    /// What plays under it.
    bed: Option<Bed>,
    /// Not the track yet: its bed alone, for this many seconds.
    wait: Option<f64>,
}

/// A track that passes the time, and the seconds before what it waits for.
struct Filler {
    track: Track,
    room: i64,
}

/// An item given to the engine. Nothing is recorded before it goes on air: we may change our mind.
struct Planned {
    number: u64,
    track_id: i64,
    seconds: i64,
    turn: Option<Turn>,
    guest: Option<Guest>,
    /// What the schedule asked for at that time.
    programme: Option<Programme>,
    /// Whether it only passes the time.
    is_filler: bool,
    /// Where the program is once it played.
    then: Progress,
    recorded: bool,
}

/// The one on air, the one that follows, and those that a refresh replaced just when they started.
const MAX_PLANNED: usize = 8;

pub struct Planner {
    station_id: i64,
    media: PathBuf,
    /// Where the program is once the item on air has played.
    progress: Progress,
    planned: VecDeque<Planned>,
    /// What plays before the clock goes on.
    guests: VecDeque<Guest>,
    /// Drawn for that point of the clock, and not heard yet: when something comes before it, it keeps its place.
    drawn: Option<(Option<Round>, i64)>,
    /// Tracks the engine could not open, and until when they are left out.
    unreadable: HashMap<i64, i64>,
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
            drawn: None,
            unreadable: HashMap::new(),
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
            if let Err(error) = record(self.station_id, on_air).await {
                // In order, the same track would come again for ever: any file is better.
                if on_air.turn.as_ref().is_some_and(|turn| turn.mode == StepMode::Sequential) {
                    return Err(error);
                }
                // On a full disk, the program goes on without its memory.
                tracing::error!(%error, "what went on air is not recorded");
            }
            on_air.recorded = true;
            self.progress = on_air.then.clone();
            match &on_air.guest {
                Some(guest) => self.guests.retain(|other| other.id != guest.id),
                // What was drawn still waits for its turn.
                None if on_air.is_filler => {}
                None => self.drawn = None,
            }
        }
        let starts_at = self.progress.ends_at.max(now);
        let station = Station::find_or_fail(self.station_id).await?;
        if self.progress.round.is_none() {
            self.progress.round = station.round.clone().map(|round| round.0);
        }
        let programme = station.programme(starts_at).await?;
        while let Some(guest) = self.guests.front().cloned() {
            if let Some(track) = Track::find(guest.track_id).await?.filter(|track| self.is_playable(track)) {
                return Ok(Some(self.plan(&station, track, None, Some(guest), programme, cut)));
            }
            self.guests.pop_front();
        }
        // The one on air may still have minutes to play when it is cut.
        let filler = self.filler(&station, if cut { now } else { starts_at }).await?;
        let room = filler.as_ref().map(|filler| filler.room * 1000);
        if let Some(programme) = &programme
            && let Some((track, turn)) = self.follow(&station, programme, starts_at, room).await?
        {
            return Ok(Some(self.plan(&station, track, Some(turn), None, Some(programme.clone()), cut)));
        }
        // Without a clock, or when nothing in it can play.
        let track = if programme.is_none() || filler.is_none() {
            let music = candidates(&station, Pool::Category(Category::Music), starts_at).await?;
            self.choose(music, None, self.drawn(None), room).await?
        } else {
            None
        };
        match (track, filler) {
            (Some(track), _) => Ok(Some(self.plan(&station, track, None, None, programme, cut))),
            (None, Some(filler)) => Ok(Some(self.plan_filler(&station, filler, programme, cut))),
            (None, None) => {
                // Any file plays meanwhile.
                self.progress.ending = None;
                Ok(None)
            }
        }
    }

    /// What passes the time from there to what cuts the program, when that is soon. Nothing without such files.
    async fn filler(&self, station: &Station, from: i64) -> laravel::Result<Option<Filler>> {
        let Some(room) = interruptions::next_cut(station, from, ENOUGH).await? else { return Ok(None) };
        let fillers = candidates(station, Pool::Category(Category::Filler), from).await?;
        let (long, short): (Vec<_>, Vec<_>) =
            fillers.into_iter().partition(|(_, filler)| filler.duration_ms >= room * 1000);
        let track = match self.choose(long, None, None, None).await? {
            Some(track) => Some(track),
            None => self.choose(short, None, None, None).await?,
        };
        Ok(track.map(|track| Filler { track, room }))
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
        self.progress.ends_at = 0;
        self.progress.ending = None;
    }

    /// Seconds before the end of the item on air from which the next one may play over it.
    pub fn overlap(&self) -> i64 {
        self.progress.ending.as_ref().map_or(0, |ending| ending.tail().ceil() as i64)
    }

    /// Prepare the files of an interruption, which play before anything else, or after the others waiting.
    /// Returns whether there are any at this time.
    pub async fn invite(&mut self, interruption: &Interruption, at: i64, first: bool) -> laravel::Result<bool> {
        let station = Station::find_or_fail(self.station_id).await?;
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
            let mut candidates = candidates(&station, Pool::Playlist(playlist_id), at).await?;
            let in_order = interruption.mode == StepMode::Sequential;
            let mut last = interruption.cursor.unwrap_or(-1);
            // Never the same file twice in a row of ads.
            while files.len() < interruption.count as usize {
                let Some(track) = self.choose(candidates.clone(), in_order.then_some(last), None, None).await? else {
                    break;
                };
                candidates.retain(|(position, candidate)| {
                    if candidate.track_id == track.id {
                        last = *position;
                    }
                    candidate.track_id != track.id
                });
                files.push((track.id, in_order.then_some(last)));
            }
        }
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

    /// The track drawn for this point of the clock, if it did not play yet.
    fn drawn(&self, round: Option<&Round>) -> Option<i64> {
        self.drawn.as_ref().filter(|(drawn, _)| drawn.as_ref() == round).map(|(_, track_id)| *track_id)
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
        programme: &Programme,
        at: i64,
        room: Option<i64>,
    ) -> laravel::Result<Option<(Track, Turn)>> {
        let clock_id = programme.clock_id;
        let steps = ClockStep::query()
            .filter(ClockStep::clock_id.eq(clock_id))
            .order_by(ClockStep::position.asc())
            .get()
            .await?;
        // It starts at the first step with each slot.
        let round = self.progress.round.as_ref().filter(|round| round.programme == *programme);
        let (mut step, mut played) = round.map_or((0, 0), |round| (round.step, round.played));
        // The step under way, then a whole round.
        for _ in 0..=steps.len() {
            // The clock may have lost steps since.
            let Some(ClockStep { playlist_id, count, mode, .. }) = steps.get(step).or(steps.first()) else { break };
            if step >= steps.len() {
                (step, played) = (0, 0);
            }
            if played < *count {
                let last = match mode {
                    StepMode::Shuffle => None,
                    StepMode::Sequential => Some(cursor(clock_id, *playlist_id).await?),
                };
                let candidates = candidates(station, Pool::Playlist(*playlist_id), at).await?;
                let is_empty = candidates.is_empty();
                let round = Round { programme: programme.clone(), step, played: played + 1 };
                if let Some(track) = self.choose(candidates, last, self.drawn(Some(&round)), room).await? {
                    return Ok(Some((track, Turn { playlist_id: *playlist_id, mode: *mode, round })));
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

    /// The one after this position, or this one, or one heard long ago. Nothing when it does not fit in the room.
    async fn choose(
        &self,
        mut candidates: Vec<(i64, Candidate)>,
        after: Option<i64>,
        drawn: Option<i64>,
        room: Option<i64>,
    ) -> laravel::Result<Option<Track>> {
        candidates.retain(|(_, track)| !self.is_left_out(track.track_id));
        let fits = |track: &Candidate| room.is_none_or(|room| track.duration_ms <= room);
        for _ in 0..MAX_MISSING {
            let id = match after {
                Some(last) => {
                    let next = candidates.iter().find(|(position, _)| *position > last).or(candidates.first());
                    next.filter(|(_, track)| fits(track)).map(|(_, track)| track.track_id)
                }
                None if candidates.iter().any(|(_, track)| Some(track.track_id) == drawn && fits(track)) => drawn,
                None => {
                    let tracks = candidates.iter().map(|(_, track)| track.clone()).collect();
                    shuffle(tracks, self.progress.last_artist.as_deref(), room, fastrand::u64(..))
                }
            };
            let Some(id) = id else { return Ok(None) };
            candidates.retain(|(_, track)| track.track_id != id);
            let Some(mut track) = Track::find(id).await? else { continue };
            if self.media.join(&track.path).is_file() {
                return Ok(Some(track));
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

    /// The program does not move meanwhile, and the file is not named.
    fn plan_filler(
        &mut self,
        station: &Station,
        Filler { track, room }: Filler,
        programme: Option<Programme>,
        cut: bool,
    ) -> Item {
        let (starts_at, _) = track.played();
        let seconds = (track.played_ms() as f64 / 1000.).min(room as f64 + PATIENCE);
        // Nothing plays over it: it fades out before.
        let ending = Ending::default();
        let mix = self.mix(&ending, seconds, cut);
        self.count += 1;
        let number = self.count;
        self.planned.push_back(Planned {
            number,
            track_id: track.id,
            seconds: seconds.round() as i64,
            turn: None,
            guest: None,
            programme,
            is_filler: true,
            then: Progress { ending: Some(ending), ..self.progress.clone() },
            recorded: false,
        });
        if self.planned.len() > MAX_PLANNED {
            self.planned.pop_front();
        }
        Item {
            path: self.media.join(&track.path),
            number,
            track_id: track.id,
            kind: Kind::Filler,
            title: FILLER_TITLE.into(),
            artist: Some(station.name.clone()),
            gain: track.gain(station),
            starts_at,
            ends_at: Some(starts_at + seconds),
            mix,
            ..Item::default()
        }
    }

    fn plan(
        &mut self,
        station: &Station,
        track: Track,
        turn: Option<Turn>,
        guest: Option<Guest>,
        programme: Option<Programme>,
        cut: bool,
    ) -> Item {
        let mut then = self.progress.clone();
        let mut origin = Origin { interruption: guest.as_ref().map(|guest| guest.name.clone()), ..Origin::default() };
        if guest.is_none() {
            self.drawn = Some((turn.as_ref().map(|turn| turn.round.clone()), track.id));
        }
        if let Some(Turn { playlist_id, round, .. }) = &turn {
            then.round = Some(round.clone());
            origin = Origin { playlist: Some(*playlist_id), slot: round.programme.slot.map(|(id, _)| id), ..origin };
        }
        let bed = guest.as_ref().and_then(|guest| guest.bed.clone());
        let wait = guest.as_ref().and_then(|guest| guest.wait);
        if track.category == Category::Music && wait.is_none() {
            then.last_artist = track.artist.clone();
        }
        let (starts_at, ends_at) = wait.map_or(track.played(), |wait| (0., Some(wait)));
        let seconds = wait.unwrap_or(track.played_ms() as f64 / 1000.);
        let ending = if wait.is_some() { Ending::default() } else { Ending::of(&track, station) };
        let mix = self.mix(&ending, seconds, cut);
        let tail = ending.tail();
        then.ending = Some(ending);
        self.count += 1;
        let number = self.count;
        // The next one starts before the end of this one.
        let lasts = (seconds - tail).round() as i64;
        self.planned.push_back(Planned {
            number,
            track_id: track.id,
            seconds: lasts,
            turn,
            guest,
            programme,
            is_filler: false,
            then,
            recorded: false,
        });
        if self.planned.len() > MAX_PLANNED {
            self.planned.pop_front();
        }
        Item {
            path: self.media.join(&track.path),
            number,
            track_id: track.id,
            origin: serde_json::to_string(&origin).unwrap_or_default(),
            kind: track.category.kind(),
            title: track.title.clone(),
            artist: track.artist.clone(),
            gain: track.gain(station),
            starts_at,
            ends_at,
            tail,
            mix,
            bed,
            silent: wait.is_some(),
        }
    }
}

/// Remember what goes on air, for the choices to come and for the next start.
async fn record(station_id: i64, Planned { track_id, turn, guest, .. }: &Planned) -> laravel::Result<()> {
    if guest.as_ref().is_some_and(|guest| guest.wait.is_some()) {
        return Ok(());
    }
    let now = now();
    db::query!("UPDATE tracks SET chosen_at = {now} WHERE id = {track_id}").update().await?;
    if let Some(Guest { interruption_id, position: Some(position), .. }) = guest {
        db::query!("UPDATE interruptions SET cursor = {position} WHERE id = {interruption_id}").update().await?;
    }
    let Some(Turn { playlist_id, mode, round }) = turn else { return Ok(()) };
    let clock_id = round.programme.clock_id;
    if *mode == StepMode::Sequential {
        // Nothing when the clock is gone, or when the track left the playlist since.
        db::query!(
            "INSERT INTO clock_cursors (clock_id, playlist_id, position)
             SELECT clocks.id, playlist_id, position FROM playlist_tracks JOIN clocks ON clocks.id = {clock_id}
             WHERE playlist_id = {playlist_id} AND track_id = {track_id}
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
    /// All those of the station.
    Category(Category),
}

/// What may start at this time in one of these, with its position.
pub async fn candidates(station: &Station, pool: Pool, at: i64) -> laravel::Result<Vec<(i64, Candidate)>> {
    #[derive(db::FromRow)]
    struct Row {
        id: i64,
        position: i64,
        artist: Option<String>,
        chosen_at: Option<i64>,
        category: Category,
        periods: db::Json<Vec<Period>>,
        duration_ms: i64,
        points: db::Json<Points>,
    }
    let query = match pool {
        Pool::Playlist(id) => {
            db::query!(
                "SELECT tracks.id, position, artist, chosen_at, category, periods, duration_ms, points FROM tracks
                 JOIN playlist_tracks ON track_id = tracks.id AND playlist_id = {id}
                 WHERE NOT missing AND error IS NULL ORDER BY position"
            )
        }
        Pool::Category(category) => {
            let id = station.id;
            db::query!(
                "SELECT id, 0 AS position, artist, chosen_at, category, periods, duration_ms, points FROM tracks
                 WHERE station_id = {id} AND category = {category} AND NOT missing AND error IS NULL"
            )
        }
    };
    let at = station.local(at);
    let rows = query.select_as::<Row>().await?;
    let allowed = rows.into_iter().filter(|row| row.category != Category::Ad || is_open(&row.periods, at));
    let candidate = |row: Row| Candidate {
        track_id: row.id,
        artist: row.artist,
        chosen_at: row.chosen_at,
        duration_ms: played_ms(&row.points, row.duration_ms),
    };
    Ok(allowed.map(|row| (row.position, candidate(row))).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{Clock, Playlist, PlaylistTrack, Slot};
    use crate::testing::station;
    use StepMode::{Sequential, Shuffle};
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
            planner.drawn = None;
            let item = planner.from(ten - 120).await?;
            assert_eq!(item.kind, Kind::Music);
            long |= item.title == "long";
        }
        assert!(long, "two minutes are enough for any track");

        // Heard last, it would come back before each interruption.
        db::query!("UPDATE tracks SET chosen_at = 5 WHERE title = 'short'").update().await?;
        planner.drawn = None;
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
    async fn an_empty_library_has_nothing_to_play(_app: Application) -> laravel::Result<()> {
        assert_eq!(Planner::new(station().await?.id, "/nowhere".into()).next(None, false).await?, None);
        Ok(())
    }
}
