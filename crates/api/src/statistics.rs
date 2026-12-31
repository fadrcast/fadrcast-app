// SPDX-License-Identifier: AGPL-3.0-only
//! Audience of a period: from the listenings while they are kept, then from what was saved before deleting them.

use crate::audience::{Audience, now};
use crate::config::Radio;
use crate::models::{Clock, Playlist, Slot, Station, Track};
use fadrcast_stats::figures::{Figures, Hour, RETENTION, Survival, figures, hours};
use fadrcast_stats::listens::{Connection, Listen, listens};
use fadrcast_stats::programming::{self, Reaction, reactions, verdict};
use futures_util::StreamExt;
use laravel::db::{self, values};
use laravel::prelude::*;
use laravel::time::civil::Date;
use laravel::time::tz::TimeZone;
use laravel::time::{Timestamp, ToSpan};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt::Write;
use tokio::sync::{Semaphore, SemaphorePermit};

const DAY: i64 = 86_400;
/// Rows written or deleted at once: the collection of listenings never waits for long.
const BATCH: usize = 1000;
/// One large computation asked by a screen at a time. They hold every listening in memory and keep a thread of the
/// server busy: side by side, they would take what the radio needs. The nightly one does not wait its turn here:
/// it runs alone by itself, and screens must not expire behind it.
static HEAVY: Semaphore = Semaphore::const_new(1);
/// A silence longer than this between two plays means that the stream was off.
const OFF_AIR: i64 = 5;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "api.ts"))]
pub enum Unit {
    Day,
    Week,
    Month,
}

impl Unit {
    /// As in the database.
    fn name(self) -> &'static str {
        match self {
            Self::Day => "day",
            Self::Week => "week",
            Self::Month => "month",
        }
    }

    /// First day of the day, week or month of this date.
    fn start_of(self, date: Date) -> Date {
        match self {
            Self::Day => date,
            Self::Week => date - i64::from(date.weekday().to_monday_zero_offset()).days(),
            Self::Month => date.first_of_month(),
        }
    }

    fn next(self, start: Date) -> Date {
        match self {
            Self::Day => start + 1.day(),
            Self::Week => start + 7.days(),
            Self::Month => start + 1.month(),
        }
    }

    fn periods(self, from: Date, to: Date) -> impl Iterator<Item = Date> {
        std::iter::successors(Some(self.start_of(from)), move |start| Some(self.next(*start)))
            .take_while(move |start| *start <= to)
    }
}

/// Days as people live them at the station.
struct Calendar(TimeZone);

impl Calendar {
    fn of(station: &Station) -> Self {
        // The name was checked when it was saved, unless it comes from the environment.
        Self(TimeZone::get(&station.timezone).unwrap_or(TimeZone::UTC))
    }

    fn date(&self, at: i64) -> Date {
        Timestamp::from_second(at).unwrap_or_default().to_zoned_datetime(self.0.clone()).date()
    }

    fn start(&self, date: Date) -> i64 {
        date.to_zoned_datetime(self.0.clone()).map_or(0, |start| start.timestamp().as_second())
    }

    /// Day of the week, from 0 (Monday), and hour.
    fn day_and_hour(&self, at: i64) -> (usize, usize) {
        let local = Timestamp::from_second(at).unwrap_or_default().to_zoned_datetime(self.0.clone());
        (local.weekday().to_monday_zero_offset() as usize, local.hour() as usize)
    }

    /// Start of each hour of the period, then its end.
    fn hours(&self, from: i64, to: i64) -> Vec<i64> {
        let mut bounds = Vec::new();
        let mut date = self.date(from);
        while self.start(date) < to {
            let next = date + 1.day();
            let hours = (self.start(date)..self.start(next)).step_by(3600);
            bounds.extend(hours.filter(|hour| (from..to).contains(hour)));
            date = next;
        }
        bounds.push(to);
        bounds
    }
}

#[derive(Clone, Debug, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "api.ts"))]
pub struct Numbers {
    /// Different people. Unknown for a period whose listenings were deleted.
    pub listeners: Option<i64>,
    pub listens: i64,
    /// Listening time of everyone.
    pub seconds: i64,
    /// Length of a listening.
    pub mean: Option<i64>,
    pub median: Option<i64>,
    /// Most people at the same time.
    pub peak: i64,
}

impl From<Figures> for Numbers {
    fn from(Figures { listeners, listens, seconds, mean, median, peak }: Figures) -> Self {
        Self { listeners: Some(listeners), listens, seconds, mean, median, peak }
    }
}

#[derive(Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "api.ts"))]
pub struct PeriodNumbers {
    #[cfg_attr(test, ts(type = "string"))]
    pub starts_on: Date,
    #[serde(flatten)]
    pub numbers: Numbers,
}

#[derive(Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "api.ts"))]
pub struct Retention {
    /// Day of the week the listenings started, from 0 (Monday). Every day without it.
    pub day: Option<usize>,
    pub listens: usize,
    /// Share of people still there after 1, 5, 15, 30 and 60 minutes.
    pub shares: [Option<f64>; RETENTION.len()],
}

#[derive(Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "api.ts"))]
pub struct Country {
    /// ISO 3166-1 code.
    pub code: Option<String>,
    pub listens: i64,
}

#[derive(Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "api.ts"))]
pub struct Report {
    #[cfg_attr(test, ts(type = "string"))]
    pub from: Date,
    #[cfg_attr(test, ts(type = "string"))]
    pub to: Date,
    pub unit: Unit,
    pub timezone: String,
    pub current: Numbers,
    /// The period of the same length just before, when the station was already there.
    pub previous: Option<Numbers>,
    pub periods: Vec<PeriodNumbers>,
    /// Average number of people at each hour (0 to 23) of each day of the week. Nothing for hours still to come.
    pub week: Vec<Vec<Option<f64>>>,
    /// Empty when the listenings of the period were deleted, like `countries`.
    pub retention: Vec<Retention>,
    pub countries: Vec<Country>,
    /// The database that knows them. Some must be named wherever their data is shown.
    pub country_source: Option<String>,
}

async fn alone() -> laravel::Result<SemaphorePermit<'static>> {
    HEAVY.acquire().await.map_err(|_| laravel::Error::msg("statistics are closed"))
}

/// The listenings of a station, and where to look for older figures.
struct History {
    station: Station,
    calendar: Calendar,
    now: i64,
    /// Listenings are complete from this moment.
    since: i64,
    /// Start of the first play.
    first: Option<i64>,
    /// By start.
    listens: Vec<Listen>,
    /// Length of the longest one.
    longest: i64,
}

impl History {
    /// With the listenings from this moment, if they are still there.
    async fn load(station: Station, from: i64) -> laravel::Result<Self> {
        #[derive(db::FromRow)]
        struct Row {
            id: i64,
            connected_at: i64,
            disconnected_at: Option<i64>,
            end_estimated: bool,
            ip_hash: Option<String>,
            user_agent: Option<String>,
            country: Option<String>,
        }
        let (id, now) = (station.id, now());
        let since = station.audience_since.unwrap_or(0);
        // One day earlier, to know that a listening goes on rather than starts.
        let from = from.max(since) - DAY;
        // Asked apart, so that each half reads its range of an index rather than every listening ever kept.
        let mut rows = db::query!(
            "SELECT id, connected_at, disconnected_at, end_estimated, ip_hash, user_agent, country
             FROM listener_sessions WHERE station_id = {id} AND disconnected_at > {from} AND NOT is_bot
             UNION ALL
             SELECT id, connected_at, disconnected_at, end_estimated, ip_hash, user_agent, country
             FROM listener_sessions WHERE station_id = {id} AND disconnected_at IS NULL AND NOT is_bot"
        )
        .cursor_as::<Row>();
        // Each person gets a number: their text is kept once, however many times they came.
        let mut people: HashMap<String, u32> = HashMap::new();
        let mut name = String::new();
        let mut connections = Vec::new();
        while let Some(row) = rows.next().await {
            let row = row?;
            name.clear();
            // Several people share the address of a home or an office: the player tells them apart a little.
            match &row.ip_hash {
                Some(address) => _ = write!(name, "{address} {}", row.user_agent.as_deref().unwrap_or_default()),
                None => _ = write!(name, "#{}", row.id),
            }
            let listener = match people.get(&name) {
                Some(listener) => *listener,
                None => {
                    let listener = people.len() as u32;
                    people.insert(name.clone(), listener);
                    listener
                }
            };
            connections.push(Connection {
                listener,
                country: row.country,
                start: row.connected_at,
                end: row.disconnected_at,
                end_estimated: row.end_estimated,
            });
        }
        drop((rows, people));
        let first =
            db::query!("SELECT MIN(started_at) FROM plays WHERE station_id = {id}").scalar::<Option<i64>>().await?;
        let mut listens = listens(connections, &cuts(id, from).await?, now);
        listens.sort_by_key(|listen| listen.start);
        Ok(Self {
            calendar: Calendar::of(&station),
            now,
            since,
            first: first.flatten(),
            longest: listens.iter().map(Listen::duration).max().unwrap_or(0),
            listens,
            station,
        })
    }

    /// Those that may count in this period: the others are not read again for each day of a year.
    fn around(&self, from: i64, to: i64) -> &[Listen] {
        let first = self.listens.partition_point(|listen| listen.start < from - self.longest);
        let end = self.listens.partition_point(|listen| listen.start < to);
        &self.listens[first..end.max(first)]
    }

    /// What happened in this period, from all its listenings.
    fn figures(&self, from: i64, to: i64) -> Figures {
        figures(self.around(from, to), from, to)
    }

    async fn numbers(&self, from: i64, to: i64) -> laravel::Result<Numbers> {
        if from >= self.since {
            return Ok(self.figures(from, to).into());
        }
        let hours = self.hours(from, to).await?;
        Ok(Numbers {
            listeners: None,
            listens: hours.iter().map(|(_, hour)| hour.listens).sum(),
            seconds: hours.iter().map(|(_, hour)| hour.seconds).sum(),
            mean: None,
            median: None,
            peak: hours.iter().map(|(_, hour)| hour.peak).max().unwrap_or(0),
        })
    }

    /// Every hour of the period, with its start.
    async fn hours(&self, from: i64, to: i64) -> laravel::Result<Vec<(i64, Hour)>> {
        let mut found = Vec::new();
        if from < self.since {
            #[derive(db::FromRow)]
            struct Row {
                starts_at: i64,
                listens: i64,
                seconds: i64,
                peak: i64,
            }
            let (id, end) = (self.station.id, to.min(self.since));
            let rows = db::query!(
                "SELECT starts_at, listens, seconds, peak FROM audience_hours
                 WHERE station_id = {id} AND starts_at >= {from} AND starts_at < {end} ORDER BY starts_at"
            )
            .select_as::<Row>()
            .await?;
            found.extend(
                rows.into_iter()
                    .map(|row| (row.starts_at, Hour { listens: row.listens, seconds: row.seconds, peak: row.peak })),
            );
        }
        let from =
            from.max(self.since).max(self.first.map_or(to, |first| self.calendar.start(self.calendar.date(first))));
        if from < to {
            let bounds = self.calendar.hours(from, to);
            let hours = hours(&self.listens, &bounds);
            found.extend(bounds.into_iter().zip(hours));
        }
        Ok(found)
    }

    async fn periods(&self, unit: Unit, from: Date, to: Date) -> laravel::Result<Vec<PeriodNumbers>> {
        #[derive(db::FromRow)]
        struct Row {
            starts_on: String,
            listeners: i64,
            listens: i64,
            seconds: i64,
            mean: Option<i64>,
            median: Option<i64>,
            peak: i64,
        }
        let (id, first, last) = (self.station.id, unit.start_of(from).to_string(), to.to_string());
        let unit_name = unit.name();
        let saved: HashMap<_, _> = db::query!(
            "SELECT starts_on, listeners, listens, seconds, mean, median, peak FROM audience_periods
             WHERE station_id = {id} AND unit = {unit_name} AND starts_on BETWEEN {first} AND {last}"
        )
        .select_as::<Row>()
        .await?
        .into_iter()
        .map(|row| {
            let Row { listeners, listens, seconds, mean, median, peak, .. } = row;
            (row.starts_on, Figures { listeners, listens, seconds, mean, median, peak })
        })
        .collect();
        let mut periods = Vec::new();
        for starts_on in unit.periods(from, to) {
            let (start, end) = (self.calendar.start(starts_on), self.calendar.start(unit.next(starts_on)));
            let numbers = match saved.get(&starts_on.to_string()) {
                Some(figures) if start < self.since => figures.clone().into(),
                _ => self.numbers(start, end).await?,
            };
            periods.push(PeriodNumbers { starts_on, numbers });
        }
        Ok(periods)
    }

    async fn week(&self, from: i64, to: i64) -> laravel::Result<Vec<Vec<Option<f64>>>> {
        let mut totals = [[(0, 0); 24]; 7];
        let first = self.first.unwrap_or(to);
        for (start, hour) in self.hours(from, to).await? {
            let elapsed = (start + 3600).min(self.now) - start.max(first);
            if elapsed > 0 {
                let (day, at) = self.calendar.day_and_hour(start);
                totals[day][at].0 += hour.seconds;
                totals[day][at].1 += elapsed;
            }
        }
        let average = |(seconds, elapsed): (i64, i64)| (elapsed > 0).then(|| seconds as f64 / elapsed as f64);
        Ok(totals.map(|day| day.map(average).to_vec()).to_vec())
    }

    /// Listenings that started in this period, if they are all there.
    fn started(&self, from: i64, to: i64) -> Vec<&Listen> {
        if from < self.since {
            return Vec::new();
        }
        self.around(from, to).iter().filter(|listen| (from..to).contains(&listen.start)).collect()
    }
}

/// When the stream went off air.
async fn cuts(station_id: i64, from: i64) -> laravel::Result<Vec<i64>> {
    let plays = db::query!(
        "SELECT started_at, ended_at FROM plays WHERE station_id = {station_id} AND started_at > {from}
         ORDER BY started_at, id"
    )
    .select_as::<(i64, Option<i64>)>()
    .await?;
    let next = plays.iter().skip(1).map(|(started_at, _)| *started_at).chain([i64::MAX]);
    let ends = plays.iter().map(|(_, ended_at)| *ended_at).zip(next);
    Ok(ends.filter_map(|(end, next)| end.filter(|end| next - end > OFF_AIR)).collect())
}

pub async fn report(station: Station, from: Date, to: Date, unit: Unit) -> laravel::Result<Report> {
    let _alone = alone().await?;
    let calendar = Calendar::of(&station);
    let (start, end) = (calendar.start(from), calendar.start(to + 1.day()));
    let previous = from - (to + 1.day() - from);
    let history = History::load(station, calendar.start(previous.min(unit.start_of(from)))).await?;
    // A period that is not over is compared to the same part of the one before.
    let previous = (calendar.start(previous), start - (end - history.now).clamp(0, end - start));
    let started = history.started(start, end);

    let mut retention = Vec::new();
    let mut countries: BTreeMap<Option<String>, i64> = BTreeMap::new();
    if !started.is_empty() {
        let mut days: [Vec<&Listen>; 7] = Default::default();
        for listen in &started {
            days[calendar.day_and_hour(listen.start).0].push(listen);
            *countries.entry(listen.country.clone()).or_default() += 1;
        }
        let shares = |day, listens: &[&Listen]| Retention {
            day,
            listens: listens.len(),
            shares: Survival::of(listens.iter().copied()).retention(),
        };
        retention.push(shares(None, &started));
        retention.extend(days.iter().enumerate().map(|(day, listens)| shares(Some(day), listens)));
    }
    let mut countries: Vec<_> = countries.into_iter().map(|(code, listens)| Country { code, listens }).collect();
    countries.sort_by_key(|country| -country.listens);

    Ok(Report {
        from,
        to,
        unit,
        timezone: history.station.timezone.clone(),
        current: history.numbers(start, end).await?,
        previous: match history.first {
            Some(first) if calendar.date(first) <= calendar.date(previous.0) => {
                Some(history.numbers(previous.0, previous.1).await?)
            }
            _ => None,
        },
        periods: history.periods(unit, from, to).await?,
        week: history.week(start, end).await?,
        retention,
        countries,
        country_source: match laravel::config().section::<Radio>().geoip_database {
            Some(_) => laravel::resolve::<Audience>().await?.country_source(),
            None => None,
        },
    })
}

#[derive(Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "api.ts"))]
#[serde(rename_all = "snake_case")]
pub enum Verdict {
    NotEnoughData,
    Usual,
    Loses,
    Keeps,
}

impl From<programming::Verdict> for Verdict {
    fn from(verdict: programming::Verdict) -> Self {
        match verdict {
            programming::Verdict::NotEnoughData => Self::NotEnoughData,
            programming::Verdict::Usual => Self::Usual,
            programming::Verdict::Loses => Self::Loses,
            programming::Verdict::Keeps => Self::Keeps,
        }
    }
}

#[derive(Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "api.ts"))]
pub struct TrackNumbers {
    pub id: i64,
    pub title: String,
    pub artist: Option<String>,
    pub plays: usize,
    /// Average number of people while it plays.
    pub listeners: f64,
    pub departures: i64,
    /// Departures there would have been during other tracks at the same hours.
    pub expected: f64,
    pub verdict: Verdict,
}

/// A playlist, or a slot of the schedule.
#[derive(Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "api.ts"))]
pub struct ProgramNumbers {
    /// Of the playlist or the slot.
    pub id: i64,
    /// Of the playlist, or of the clock of the slot.
    pub name: String,
    /// Colour of the clock.
    pub color: Option<i64>,
    /// Time on air.
    pub seconds: i64,
    /// Average number of people meanwhile.
    pub listeners: f64,
    /// Listenings that started meanwhile, how long half of them last at least, and the share that lasts 15 minutes.
    pub listens: usize,
    pub median: Option<i64>,
    pub stay: Option<f64>,
}

#[derive(Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "api.ts"))]
pub struct Programming {
    pub tracks: Vec<TrackNumbers>,
    pub playlists: Vec<ProgramNumbers>,
    pub slots: Vec<ProgramNumbers>,
}

#[derive(db::FromRow)]
struct PlayRow {
    id: i64,
    track_id: Option<i64>,
    playlist_id: Option<i64>,
    slot_id: Option<i64>,
    kind: String,
    started_at: i64,
    ended_at: Option<i64>,
    audience_seconds: Option<i64>,
    audience_departures: Option<i64>,
    audience_expected: Option<f64>,
}

impl PlayRow {
    fn saved(&self) -> Reaction {
        Reaction {
            seconds: self.audience_seconds.unwrap_or(0),
            departures: self.audience_departures.unwrap_or(0),
            expected: self.audience_expected.unwrap_or(0.),
        }
    }
}

/// Every play since this moment, with the reaction of the audience.
async fn plays(history: &History, from: i64) -> laravel::Result<Vec<(PlayRow, Reaction)>> {
    let id = history.station.id;
    // People react the same way all the time: what is usual comes from every listening there is.
    let from = from.min(history.since);
    let rows = db::query!(
        "SELECT id, track_id, playlist_id, slot_id, kind, started_at, ended_at,
         audience_seconds, audience_departures, audience_expected
         FROM plays WHERE station_id = {id} AND started_at >= {from} ORDER BY started_at, id"
    )
    .select_as::<PlayRow>()
    .await?;
    let old = rows.partition_point(|row| row.started_at < history.since);
    let next = rows[old..].iter().skip(1).map(|row| row.started_at).chain([history.now]);
    let plays: Vec<_> = rows[old..]
        .iter()
        .zip(next)
        .map(|(row, next)| programming::Play {
            start: row.started_at,
            end: row.ended_at.unwrap_or(history.now).min(next).max(row.started_at),
            // A forgotten track is only itself.
            track: row.track_id.unwrap_or(-row.id),
            moment: match row.kind.as_str() {
                "music" => {
                    let (day, hour) = history.calendar.day_and_hour(row.started_at);
                    hour as u16 / 3 + if day < 5 { 0 } else { 8 }
                }
                // People behave differently: neither compared to music, nor the opposite.
                "jingle" => 100,
                "podcast" => 102,
                "ad" => 103,
                "filler" => 104,
                _ => 101,
            },
        })
        .collect();
    let new = reactions(&plays, &history.listens);
    let reactions: Vec<_> = rows[..old].iter().map(PlayRow::saved).chain(new).collect();
    Ok(rows.into_iter().zip(reactions).collect())
}

pub async fn programming(station: Station, from: Date, to: Date) -> laravel::Result<Programming> {
    let _alone = alone().await?;
    let station_id = station.id;
    let calendar = Calendar::of(&station);
    let (start, end) = (calendar.start(from), calendar.start(to + 1.day()));
    let history = History::load(station, 0).await?;
    let mut plays = plays(&history, start).await?;
    plays.retain(|(play, _)| (start..end).contains(&play.started_at));

    let mut tracks: HashMap<i64, Vec<usize>> = HashMap::new();
    let mut playlists: HashMap<i64, Vec<usize>> = HashMap::new();
    let mut slots: HashMap<i64, Vec<usize>> = HashMap::new();
    for (index, (play, _)) in plays.iter().enumerate() {
        // A jingle belongs to the slot, not to the playlist of the jingles.
        let music = play.kind == "music";
        for (id, groups) in [
            (play.track_id.filter(|_| music), &mut tracks),
            (play.playlist_id.filter(|_| music), &mut playlists),
            (play.slot_id, &mut slots),
        ] {
            if let Some(id) = id {
                groups.entry(id).or_default().push(index);
            }
        }
    }
    let length = |play: &PlayRow| play.ended_at.unwrap_or(history.now) - play.started_at;
    let total = |indexes: &[usize]| {
        indexes.iter().fold((0, Reaction::default()), |(seconds, sum), index| {
            let (play, reaction) = &plays[*index];
            (
                seconds + length(play),
                Reaction {
                    seconds: sum.seconds + reaction.seconds,
                    departures: sum.departures + reaction.departures,
                    expected: sum.expected + reaction.expected,
                },
            )
        })
    };
    let average = |seconds: i64, airtime: i64| if airtime > 0 { seconds as f64 / airtime as f64 } else { 0. };

    let mut found = Vec::new();
    for track in Track::query().filter(Track::station_id.eq(station_id)).get().await? {
        let Some(indexes) = tracks.get(&track.id) else { continue };
        let (airtime, Reaction { seconds, departures, expected }) = total(indexes);
        found.push(TrackNumbers {
            id: track.id,
            title: track.title,
            artist: track.artist,
            plays: indexes.len(),
            listeners: average(seconds, airtime),
            departures,
            expected,
            verdict: verdict(indexes.len(), departures, expected).into(),
        });
    }

    let mut during: HashMap<usize, Vec<&Listen>> = HashMap::new();
    for listen in history.started(start, end) {
        let index = plays.partition_point(|(play, _)| play.started_at <= listen.start);
        if let Some(index) = index.checked_sub(1)
            && plays[index].0.ended_at.is_none_or(|end| listen.start < end)
        {
            during.entry(index).or_default().push(listen);
        }
    }
    let program = |id: i64, name: String, color: Option<i64>, indexes: &[usize]| {
        let (airtime, reaction) = total(indexes);
        let listens: Vec<_> = indexes.iter().filter_map(|index| during.get(index)).flatten().copied().collect();
        let survival = Survival::of(listens.iter().copied());
        ProgramNumbers {
            id,
            name,
            color,
            seconds: airtime,
            listeners: average(reaction.seconds, airtime),
            listens: listens.len(),
            median: survival.median(),
            stay: survival.share_after(15 * 60).filter(|_| !listens.is_empty()),
        }
    };
    let names: HashMap<_, _> = Playlist::query()
        .filter(Playlist::station_id.eq(station_id))
        .get()
        .await?
        .into_iter()
        .map(|playlist| (playlist.id, playlist.name))
        .collect();
    let name = |id: i64| names.get(&id).cloned().unwrap_or_default();
    let mut result = Programming {
        tracks: found,
        playlists: playlists.iter().map(|(id, indexes)| program(*id, name(*id), None, indexes)).collect(),
        slots: Vec::new(),
    };
    let clocks = Clock::query().filter(Clock::station_id.eq(station_id)).get().await?;
    for slot in Slot::query().filter(Slot::station_id.eq(station_id)).get().await? {
        if let Some(indexes) = slots.get(&slot.id)
            && let Some(clock) = clocks.iter().find(|clock| clock.id == slot.clock_id)
        {
            result.slots.push(program(slot.id, clock.name.clone(), Some(clock.color), indexes));
        }
    }
    result.tracks.sort_by(|a, b| b.listeners.total_cmp(&a.listeners).then(a.id.cmp(&b.id)));
    for programs in [&mut result.playlists, &mut result.slots] {
        programs.sort_by(|a, b| b.listeners.total_cmp(&a.listeners).then(a.id.cmp(&b.id)));
    }
    Ok(result)
}

/// Save the figures of the past, then delete the listenings that are too old to be kept.
pub async fn consolidate() -> laravel::Result<()> {
    let days = laravel::config().section::<Radio>().audience_retention()?;
    for station in Station::query().get().await? {
        let id = station.id;
        // The figures of the others must not wait for those of one station.
        if let Err(error) = consolidate_station(station, days).await {
            tracing::error!(station = id, %error, "statistics not consolidated");
        }
    }
    delete().await
}

async fn consolidate_station(station: Station, days: i64) -> laravel::Result<()> {
    save_periods(&station).await?;
    let calendar = Calendar::of(&station);
    let limit = calendar.start(calendar.date(now()) - days.days());
    if limit > station.audience_since.unwrap_or(0) {
        close(station, limit).await?;
    }
    Ok(())
}

/// Days, weeks and months are saved as soon as they are over, while all their listenings are there.
async fn save_periods(station: &Station) -> laravel::Result<()> {
    let (id, since) = (station.id, station.audience_since.unwrap_or(0));
    let calendar = Calendar::of(station);
    let first = db::query!("SELECT MIN(connected_at) FROM listener_sessions WHERE station_id = {id}")
        .scalar::<Option<i64>>()
        .await?
        .flatten();
    let Some(first) = first.map(|first| first.max(since)) else { return Ok(()) };
    let saved: HashSet<(String, String)> =
        db::query!("SELECT unit, starts_on FROM audience_periods WHERE station_id = {id}")
            .select_as::<(String, String)>()
            .await?
            .into_iter()
            .collect();
    // One more day, for most listenings to be over.
    let over = calendar.date(now() - DAY);
    let mut missing = Vec::new();
    for unit in [Unit::Day, Unit::Week, Unit::Month] {
        for starts_on in unit.periods(calendar.date(first), over) {
            let (start, end) = (calendar.start(starts_on), calendar.start(unit.next(starts_on)));
            let known = saved.contains(&(unit.name().to_owned(), starts_on.to_string()));
            if !known && start >= since && end <= calendar.start(over) {
                missing.push((unit, starts_on, start, end));
            }
        }
    }
    let Some(from) = missing.iter().map(|(.., start, _)| *start).min() else { return Ok(()) };
    let history = History::load(station.clone(), from).await?;
    for (unit, starts_on, start, end) in missing {
        let Figures { listeners, listens, seconds, mean, median, peak } = history.figures(start, end);
        db::table("audience_periods")
            .insert(values! {
                station_id: id,
                unit: unit.name(),
                starts_on: starts_on.to_string(),
                listeners: listeners,
                listens: listens,
                seconds: seconds,
                mean: mean,
                median: median,
                peak: peak,
            })
            .await?;
    }
    Ok(())
}

/// From now on, the figures before `limit` come from what is saved here.
async fn close(station: Station, limit: i64) -> laravel::Result<()> {
    let id = station.id;
    let history = History::load(station, 0).await?;
    let plays = plays(&history, history.since).await?;
    let closed: Vec<_> = plays.iter().filter(|(play, _)| (history.since..limit).contains(&play.started_at)).collect();
    let hours = history.hours(history.since, limit).await?;
    let seconds: i64 = hours.iter().map(|(_, hour)| hour.seconds).sum();
    db::transaction(async |tx| {
        for hours in hours.chunks(BATCH) {
            let rows: Vec<_> = hours
                .iter()
                .map(|(starts_at, hour)| {
                    values! {
                        station_id: id,
                        starts_at: *starts_at,
                        listens: hour.listens,
                        seconds: hour.seconds,
                        peak: hour.peak,
                    }
                })
                .collect();
            db::table("audience_hours").insert(rows).await?;
        }
        for (play, reaction) in &closed {
            let (play, Reaction { seconds, departures, expected }) = (play.id, *reaction);
            db::query!(
                tx,
                "UPDATE plays SET audience_seconds = {seconds}, audience_departures = {departures},
                 audience_expected = {expected} WHERE id = {play}"
            )
            .update()
            .await?;
        }
        // Listenings are gone for good: make sure that what replaces them is there.
        let since = history.since;
        let saved = db::query!(
            tx,
            "SELECT COALESCE(SUM(seconds), 0) FROM audience_hours
             WHERE station_id = {id} AND starts_at >= {since} AND starts_at < {limit}"
        )
        .scalar::<i64>()
        .await?;
        if saved != Some(seconds) {
            return Err(laravel::Error::msg("the audience of the past was not saved: nothing is deleted"));
        }
        db::query!(tx, "UPDATE stations SET audience_since = {limit} WHERE id = {id}").update().await?;
        Ok(())
    })
    .await
}

/// A listening that goes on after the limit is kept: it still counts afterwards.
async fn delete() -> laravel::Result<()> {
    let batch = BATCH as i64;
    let mut total = 0;
    loop {
        let deleted = db::query!(
            "DELETE FROM listener_sessions WHERE id IN (
             SELECT listener_sessions.id FROM listener_sessions JOIN stations ON stations.id = station_id
             WHERE disconnected_at < audience_since - {DAY} LIMIT {batch})"
        )
        .delete()
        .await?;
        total += deleted;
        if deleted < BATCH as u64 {
            break;
        }
    }
    if total > 0 {
        tracing::info!(total, "old listenings deleted, their figures are kept");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use laravel::Application;
    use laravel::model::create;

    /// Monday 2 March 2026 at midnight in Paris: far enough in the past to be purged, and in the winter.
    const MONDAY: i64 = 1_772_406_000;
    const HOUR: i64 = 3600;

    async fn station() -> laravel::Result<i64> {
        let station = crate::testing::station().await?;
        db::query!("UPDATE stations SET timezone = 'Europe/Paris'").update().await?;
        Ok(station.id)
    }

    async fn listen(station_id: i64, who: &str, start: i64, seconds: i64) -> laravel::Result<()> {
        create!(crate::models::ListenerSession {
            station_id,
            client_id: 1,
            connected_at: start,
            disconnected_at: Some(start + seconds),
            last_seen_at: start + seconds,
            ip_hash: Some(who.to_owned()),
            user_agent: Some("player".to_owned()),
            country: Some("FR".to_owned()),
        })
        .await?;
        Ok(())
    }

    async fn play(station_id: i64, start: i64, seconds: i64) -> laravel::Result<()> {
        create!(crate::models::Play {
            station_id,
            kind: "music",
            title: "Rain",
            path: "rain.mp3",
            started_at: start,
            ended_at: Some(start + seconds),
        })
        .await?;
        Ok(())
    }

    fn date(text: &str) -> Date {
        text.parse().unwrap()
    }

    #[laravel::test(app = crate::testing::create)]
    async fn someone_who_stayed_for_days_counts_on_each_of_them(_app: Application) -> laravel::Result<()> {
        let id = station().await?;
        play(id, MONDAY - 40 * DAY, 100 * DAY).await?;
        listen(id, "night", MONDAY - DAY / 2, 5 * DAY).await?;
        for day in 0..4 {
            listen(id, "short", MONDAY + day * DAY + HOUR, HOUR).await?;
        }
        let station = Station::find_or_fail(id).await?;
        let report = report(station, date("2026-03-03"), date("2026-03-04"), Unit::Day).await?;
        for period in &report.periods {
            assert_eq!((period.numbers.listeners, period.numbers.seconds), (Some(2), DAY + HOUR));
        }
        Ok(())
    }

    #[laravel::test(app = crate::testing::create)]
    async fn uniques_are_counted_by_day_week_and_month(_app: Application) -> laravel::Result<()> {
        let id = station().await?;
        play(id, MONDAY - 40 * DAY, 100 * DAY).await?;
        // Anna on Monday, just before midnight in Paris, then on Tuesday. Bob on Sunday. Anna the week after.
        listen(id, "anna", MONDAY + 23 * HOUR + 1800, 600).await?;
        listen(id, "anna", MONDAY + DAY + 9 * HOUR, 600).await?;
        listen(id, "bob", MONDAY + 6 * DAY + 9 * HOUR, 600).await?;
        listen(id, "anna", MONDAY + 7 * DAY + 9 * HOUR, 600).await?;
        // February: another month, but the same week as nobody.
        listen(id, "carl", MONDAY - 2 * DAY + 9 * HOUR, 600).await?;

        let listeners = async |unit, from, to| -> laravel::Result<Vec<_>> {
            let report = report(crate::testing::station().await?, date(from), date(to), unit).await?;
            let periods = report.periods.iter();
            Ok(periods.map(|period| (period.starts_on.to_string(), period.numbers.listeners.unwrap())).collect())
        };
        let days = listeners(Unit::Day, "2026-03-02", "2026-03-04").await?;
        assert_eq!(days, [("2026-03-02".into(), 1), ("2026-03-03".into(), 1), ("2026-03-04".into(), 0)]);
        let weeks = listeners(Unit::Week, "2026-02-28", "2026-03-09").await?;
        assert_eq!(weeks, [("2026-02-23".into(), 1), ("2026-03-02".into(), 2), ("2026-03-09".into(), 1)]);
        let months = listeners(Unit::Month, "2026-02-01", "2026-03-31").await?;
        assert_eq!(months, [("2026-02-01".into(), 1), ("2026-03-01".into(), 2)]);

        let report =
            report(crate::testing::station().await?, date("2026-03-02"), date("2026-03-08"), Unit::Day).await?;
        assert_eq!((report.current.listeners, report.current.listens, report.current.seconds), (Some(2), 3, 1800));
        assert_eq!(report.previous.unwrap().listeners, Some(1));
        assert_eq!(report.week[1][9], Some(600. / 3600.));
        assert_eq!(report.countries[0].listens, 3);
        assert_eq!(report.retention[0].shares[1..3], [Some(1.), Some(0.)]);
        Ok(())
    }

    #[laravel::test(app = crate::testing::create)]
    async fn figures_outlive_the_listenings(_app: Application) -> laravel::Result<()> {
        let id = station().await?;
        for day in 0..31 {
            for hour in 0..24 {
                play(id, MONDAY + day * DAY + hour * HOUR, HOUR).await?;
            }
            listen(id, "anna", MONDAY + day * DAY + 9 * HOUR, 1200).await?;
            listen(id, &format!("someone {day}"), MONDAY + day * DAY + 9 * HOUR + 600, 5400).await?;
        }
        let recent = now() - 2 * DAY;
        play(id, recent, HOUR).await?;
        listen(id, "anna", recent, 600).await?;

        let (from, to) = (date("2026-03-02"), date("2026-04-01"));
        let before = report(crate::testing::station().await?, from, to, Unit::Week).await?;
        let reactions = async || -> laravel::Result<(f64, i64)> {
            let plays = plays(&History::load(crate::testing::station().await?, 0).await?, MONDAY).await?;
            let old = plays.iter().filter(|(play, _)| play.started_at < MONDAY + 31 * DAY);
            Ok(old.fold((0., 0), |sum, (_, own)| (sum.0 + own.expected, sum.1 + own.seconds)))
        };
        let reactions_before = reactions().await?;

        consolidate().await?;
        // Doing it twice changes nothing.
        consolidate().await?;

        let left = db::query!("SELECT COUNT(*) FROM listener_sessions").scalar::<i64>().await?;
        assert_eq!(left, Some(1), "only the recent one is left");
        let after = report(crate::testing::station().await?, from, to, Unit::Week).await?;
        assert_eq!(after.current.listeners, None);
        assert_eq!(after.current.seconds, before.current.seconds);
        assert_eq!((after.current.listens, after.current.peak), (62, 2));
        assert_eq!(after.week, before.week);
        let periods = |report: &Report| -> Vec<_> {
            report.periods.iter().map(|period| format!("{} {:?}", period.starts_on, period.numbers)).collect()
        };
        assert_eq!(periods(&after), periods(&before));
        assert_eq!(after.periods[0].numbers.listeners, Some(8));
        assert_eq!(reactions().await?, reactions_before);
        Ok(())
    }
}
