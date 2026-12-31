// SPDX-License-Identifier: AGPL-3.0-only
//! The public API, under `/api/v1`. It has types of its own: the interface may change without breaking the sites that
//! use it, and nothing private slips in. Every time is in ISO 8601, with the offset of the station.

use crate::audience;
use crate::channels::Channels;
use crate::models::{Category, Clock, Interruption, Play, Playlist, Programme, Slot, Station, Track};
use crate::radio::current_play;
use fadrcast_schedule::Recurrence;
use laravel::prelude::*;
use laravel::time::civil::{Date, DateTime};
use laravel::time::{Timestamp, ToSpan};
use laravel::validation::invalid;
use serde::Serialize;
use std::collections::HashMap;
use std::sync::Arc;

/// What the history shows: neither jingles, nor ads, nor fillers.
const TITLES: [&str; 3] = ["music", "podcast", "live"];

#[derive(Serialize)]
pub struct Now {
    /// Time of the server: clocks of browsers are often wrong.
    time: String,
    on_air: Option<Title>,
    /// When the next item should start. Nothing during a live: nobody knows.
    next_at: Option<String>,
}

#[derive(Serialize)]
pub struct Title {
    /// `music`, `podcast` or `live`; on air, also `jingle`, `ad` or `filler`.
    kind: String,
    title: String,
    artist: Option<String>,
    /// Its image, or the one of the station.
    cover_url: Option<String>,
    started_at: String,
    /// Nothing while it is on air.
    ended_at: Option<String>,
}

impl Title {
    fn new(play: Play, track: Option<&Track>, station: &Station) -> Self {
        let track = track.filter(|_| !play.is_filler());
        let cover = track.and_then(|track| track.cover.as_ref()).or(station.cover.as_ref());
        Self {
            cover_url: cover.map(|cover| format!("{}/covers/{cover}.jpg", laravel::config().app.url)),
            started_at: station.iso(play.started_at),
            ended_at: play.ended_at.map(|at| station.iso(at)),
            kind: play.kind,
            title: play.title,
            artist: play.artist,
        }
    }
}

pub async fn now(channels: Inject<Channels>, station: Station) -> laravel::Result<Json<Now>> {
    let time = audience::now();
    let Some(play) = current_play(station.id).await? else {
        return Ok(Json(Now { time: station.iso(time), on_air: None, next_at: None }));
    };
    let track = match play.track_id {
        Some(id) => Track::find(id).await?,
        None => None,
    };
    let next_at = match &track {
        Some(track) if play.kind != "live" => {
            let overlap = channels.of(&station).autodj.planned().map_or(0., |next| next.overlap);
            let end = play.started_at as f64 + track.played_ms() as f64 / 1000. - overlap;
            let cut = next_cut(&station, &play, time).await?;
            Some(cut.map_or(end.round() as i64, |cut| cut.min(end.round() as i64)))
        }
        _ => None,
    };
    Ok(Json(Now {
        time: station.iso(time),
        next_at: next_at.map(|at| station.iso(at)),
        on_air: Some(Title::new(play, track.as_ref(), &station)),
    }))
}

/// When the schedule cuts what is on air, unless it ends before.
async fn next_cut(station: &Station, play: &Play, now: i64) -> laravel::Result<Option<i64>> {
    let interruptions = Interruption::query()
        .filter(Interruption::station_id.eq(station.id) & Interruption::active.eq(true))
        .filter(Interruption::on_time.eq(true))
        .get()
        .await?;
    let mut cuts: Vec<_> = interruptions.iter().map(Interruption::times).collect();
    // A slot does not cut an interruption, nor a track that was chosen for it.
    if play.interruption.is_none() {
        let slots = Slot::query().filter(Slot::station_id.eq(station.id) & Slot::on_time.eq(true)).get().await?;
        let others = slots.into_iter().filter(|slot| Some(slot.id) != play.slot_id);
        cuts.extend(others.map(|slot| Recurrence {
            days: slot.days.0,
            starts_at: slot.starts_at as u32,
            repeat: None,
        }));
    }
    let minute = station.local_minute(now);
    let wait = cuts.iter().filter_map(|times| times.waits(minute).first().copied()).min();
    Ok(wait.map(|wait| station.later(now, wait)))
}

/// Read by hand, like those of the schedule: the framework ignores what it cannot read, and the answer to another
/// question looks right.
#[laravel::query]
pub struct Filters {
    /// From 1 to 100. 20 when it is not given.
    limit: Option<String>,
    /// When the titles started: from this time, and before that one.
    from: Option<String>,
    to: Option<String>,
}

#[derive(Serialize)]
pub struct History {
    titles: Vec<Title>,
}

/// What went on air, the most recent first, with what is there now.
pub async fn history(station: Station, Query(filters): Query<Filters>) -> laravel::Result<Json<History>> {
    const EXPECTED: &str = "Expected a date such as 2026-01-05, 2026-01-05T10:00:00 (time of the station), \
                            2026-01-05T09:00:00Z or 2026-01-05T10:00:00%2B01:00 (in an address, + is written %2B).";
    let Some(limit) = number(filters.limit, 20, 100) else {
        invalid!(limit => "Expected a number from 1 to 100.");
    };
    let from = filters.from.map(|text| moment(&station, &text));
    let to = filters.to.map(|text| moment(&station, &text));
    if from == Some(None) {
        invalid!(from => EXPECTED);
    }
    if to == Some(None) {
        invalid!(to => EXPECTED);
    }
    let plays = Play::query()
        .filter(Play::station_id.eq(station.id) & Play::kind.is_in(TITLES))
        .when_some(from.flatten(), |query, from| query.filter(Play::started_at.ge(from)))
        .when_some(to.flatten(), |query, to| query.filter(Play::started_at.lt(to)))
        .order_by(Play::id.desc())
        .limit(limit)
        .get()
        .await?;
    let tracks = Track::query().filter(Track::id.is_in(plays.iter().filter_map(|play| play.track_id))).get().await?;
    let tracks: HashMap<_, _> = tracks.into_iter().map(|track| (track.id, track)).collect();
    let titles = plays.into_iter().map(|play| {
        let track = play.track_id.and_then(|id| tracks.get(&id));
        Title::new(play, track, &station)
    });
    Ok(Json(History { titles: titles.collect() }))
}

/// From 1 to `most`.
fn number(text: Option<String>, usual: u64, most: u64) -> Option<u64> {
    text.map_or(Some(usual), |text| text.parse().ok()).filter(|number| (1..=most).contains(number))
}

/// The Unix time of a date, at the station unless it says where.
fn moment(station: &Station, text: &str) -> Option<i64> {
    if let Ok(at) = text.parse::<Timestamp>() {
        return Some(at.as_second());
    }
    Some(text.parse::<DateTime>().ok()?.in_tz(&station.timezone).ok()?.timestamp().as_second())
}

#[laravel::query]
pub struct Days {
    /// The first day, at the station. Today when it is not given.
    from: Option<String>,
    /// From 1 to 7. 7 when it is not given.
    days: Option<String>,
}

#[derive(Serialize)]
pub struct Schedule {
    timezone: String,
    programmes: Vec<Airing>,
}

/// A programme from its start to its end.
#[derive(Serialize)]
pub struct Airing {
    /// Nothing: any music of the library.
    name: Option<String>,
    starts_at: String,
    ends_at: String,
    /// Whether it starts at this very second, or after the title on air.
    on_time: bool,
    interruptions: Vec<Break>,
}

#[derive(Serialize)]
pub struct Break {
    name: String,
    /// What it plays. Nothing when its files are gone.
    kind: Option<Category>,
    at: String,
    on_time: bool,
}

/// The programmes of these days, one after the other, with what interrupts them, except what the station
/// keeps to itself.
pub async fn schedule(station: Station, Query(days): Query<Days>) -> laravel::Result<Json<Schedule>> {
    let Some(count) = number(days.days, 7, 7) else {
        invalid!(days => "Expected a number from 1 to 7.");
    };
    let Some(first) = days.from.map_or_else(|| Some(station.today()), |text| text.parse::<Date>().ok()) else {
        invalid!(from => "Expected a day such as 2026-01-05.");
    };
    let midnight = |day: Date| Some(day.in_tz(&station.timezone).ok()?.timestamp().as_second());
    let after = first.checked_add((count as i64).days()).ok();
    let (Some(start), Some(end)) = (midnight(first), after.and_then(midnight)) else {
        invalid!(from => "This date is too far.");
    };

    let slots = Slot::query().filter(Slot::station_id.eq(station.id)).get().await?;
    let slots: Vec<_> = slots.iter().map(|slot| (slot.hours(), slot)).collect();
    let clocks = Clock::query().filter(Clock::station_id.eq(station.id)).get().await?;
    let clocks: HashMap<_, _> = clocks.into_iter().map(|clock| (clock.id, clock.name)).collect();
    let interruptions = interruptions(&station).await?;
    let on_air = |at| {
        let minute = station.local_minute(at);
        let slot = slots.iter().find(|(hours, _)| hours.covers(minute)).map(|(_, slot)| *slot);
        Ok::<_, laravel::Error>((slot, station.programme_of(slot, at)?))
    };

    // The first one may have started the day before.
    let mut at = match on_air(start)?.1 {
        Some(Programme { slot: Some((_, started)), .. }) => {
            started.in_tz(&station.timezone)?.timestamp().as_second().min(start)
        }
        _ => start,
    };
    let mut programmes: Vec<Airing> = Vec::new();
    let mut last = None;
    // Minute by minute, as the station does: a change of hour gives the same result.
    loop {
        let (slot, programme) = on_air(at)?;
        let begins = last.as_ref() != Some(&programme);
        // Writing a date is what costs here: only when a programme ends, not at each of its minutes.
        if begins && let Some(airing) = programmes.last_mut() {
            airing.ends_at = station.iso(at);
        }
        // The last one goes on until its end.
        if at >= end && (begins || slot.is_none()) {
            break;
        }
        if begins {
            programmes.push(Airing {
                name: programme.as_ref().and_then(|programme| clocks.get(&programme.clock_id).cloned()),
                starts_at: station.iso(at),
                ends_at: String::new(),
                on_time: slot.is_some_and(|slot| slot.on_time),
                interruptions: Vec::new(),
            });
            last = Some(programme);
        }
        let airing = programmes.last_mut().expect("the first minute begins one");
        for (interruption, kind) in interruptions.get(&station.local_minute(at)).into_iter().flatten() {
            airing.interruptions.push(Break {
                name: interruption.name.clone(),
                kind: *kind,
                at: station.iso(at),
                on_time: interruption.on_time,
            });
        }
        at += 60;
    }
    if let Some(airing) = programmes.last_mut() {
        airing.ends_at = station.iso(at);
    }
    Ok(Json(Schedule { timezone: station.timezone, programmes }))
}

type Breaks = HashMap<u32, Vec<(Arc<Interruption>, Option<Category>)>>;

/// What interrupts the programmes at each minute of the week, in the order it plays.
async fn interruptions(station: &Station) -> laravel::Result<Breaks> {
    let interruptions = Interruption::query()
        .filter(Interruption::station_id.eq(station.id) & Interruption::active.eq(true))
        .filter(Interruption::public.eq(true))
        .order_by(Interruption::on_time.desc())
        .order_by(Interruption::position.asc())
        .order_by(Interruption::id.asc())
        .get()
        .await?;
    let tracks = Track::query().filter(Track::id.is_in(interruptions.iter().filter_map(|each| each.track_id)));
    let tracks: HashMap<_, _> = tracks.get().await?.into_iter().map(|track| (track.id, track.category)).collect();
    let playlists = Playlist::query().filter(Playlist::station_id.eq(station.id)).get().await?;
    let playlists: HashMap<_, _> = playlists.into_iter().map(|playlist| (playlist.id, playlist.category)).collect();
    let mut breaks = Breaks::new();
    for interruption in interruptions {
        let track = interruption.track_id.and_then(|id| tracks.get(&id));
        let playlist = interruption.playlist_id.and_then(|id| playlists.get(&id));
        let kind = if interruption.ads { Some(Category::Ad) } else { track.or(playlist).copied() };
        let interruption = Arc::new(interruption);
        for minute in interruption.times().times() {
            breaks.entry(minute).or_default().push((interruption.clone(), kind));
        }
    }
    Ok(breaks)
}
