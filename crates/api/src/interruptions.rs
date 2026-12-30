// SPDX-License-Identifier: AGPL-3.0-only
//! What plays at a given time, over the clocks: ads, news, time signals.

use crate::audience::now;
use crate::autodj::Planner;
use crate::models::{Category, Interruption, MissReason, MissedInterruption, PlaylistTrack, Slot, Station, Track};
use fadrcast_engine::{Engine, LEAD};
use fadrcast_schedule::{Period, Recurrence, fill, is_open};
use laravel::db;
use laravel::model::create;
use laravel::time::civil::DateTime;
use serde::Serialize;
use std::collections::{HashMap, HashSet};

/// Seconds after which an interruption that nobody could play is given up: the server was down, or off the air.
const LATE: i64 = 180;
/// Missed interruptions are kept this long, in seconds.
const MEMORY: i64 = 400 * 86_400;

/// Watches the time while the station is on air.
#[derive(Default)]
pub struct Watch {
    /// Unix time of the last minute that is settled.
    settled: i64,
    /// The last minute whose interruptions cut the program.
    pub cut_at: i64,
}

impl Watch {
    /// What was due before this time is no concern of this one.
    pub fn since(now: i64) -> Self {
        Self { settled: now - 1, cut_at: 0 }
    }

    /// Called every second. A cut is prepared ahead: it falls on time.
    pub async fn tick(
        &mut self,
        station_id: i64,
        planner: &mut Planner,
        engine: &dyn Engine,
        live: bool,
        now: i64,
    ) -> laravel::Result<()> {
        let ahead = now + LEAD + planner.overlap();
        let oldest = (now - LATE).max(self.settled) / 60 + 1;
        let (mut waiting, mut cut_at) = (false, None);
        // After a pause of the server, only the last time of each one matters: it settles those before.
        for minute in (oldest..=ahead / 60).rev().map(|minute| minute * 60) {
            let due = due(station_id, minute).await?;
            let cut = due.iter().any(|interruption| interruption.on_time);
            if minute > now && !cut {
                // Something may still be added, or wait for the end of the track.
                continue;
            }
            self.settled = self.settled.max(minute);
            if live {
                miss(&due, minute, MissReason::Live).await?;
            } else if play(planner, &due, minute).await? {
                waiting = true;
                cut_at = cut_at.or(cut.then_some(minute));
            }
        }
        // The program is cut once, whatever comes.
        if let Some(minute) = cut_at {
            self.cut_at = minute;
            engine.cut(minute);
        } else if waiting {
            engine.refresh();
        }
        Ok(())
    }
}

/// The interruptions of this minute that did not happen yet, those on time first.
async fn due(station_id: i64, at: i64) -> laravel::Result<Vec<Interruption>> {
    let station = Station::find_or_fail(station_id).await?;
    Ok(Agenda::load(&station).await?.at(at).into_iter().cloned().collect())
}

/// Hand them to the planner. Returns whether anything plays.
async fn play(planner: &mut Planner, due: &[Interruption], at: i64) -> laravel::Result<bool> {
    let mut any = false;
    let mut empty = Vec::new();
    // Those on time go before what already waits: the last one first, since each goes to the front.
    let on_time = due.iter().filter(|interruption| interruption.on_time).rev();
    let others = due.iter().filter(|interruption| !interruption.on_time);
    for interruption in on_time.chain(others) {
        if planner.invite(interruption, at, interruption.on_time).await? {
            any = true;
            done(interruption.id, at).await?;
        } else {
            empty.push(interruption.clone());
        }
    }
    miss(&empty, at, MissReason::Empty).await?;
    Ok(any)
}

/// What happens at a given time, to look at many of them.
pub struct Agenda<'a> {
    station: &'a Station,
    slots: Vec<Slot>,
    interruptions: Vec<Interruption>,
}

impl<'a> Agenda<'a> {
    pub async fn load(station: &'a Station) -> laravel::Result<Self> {
        let interruptions = Interruption::query()
            .filter(Interruption::station_id.eq(station.id) & Interruption::active.eq(true))
            .order_by(Interruption::on_time.desc())
            .order_by(Interruption::position.asc())
            .order_by(Interruption::id.asc())
            .get()
            .await?;
        let slots = Slot::query().filter(Slot::station_id.eq(station.id)).get().await?;
        Ok(Self { station, slots, interruptions })
    }

    /// The interruptions of this minute that did not happen yet, those on time first.
    pub fn at(&self, at: i64) -> Vec<&Interruption> {
        let minute = self.station.local_minute(at);
        let is_due = |each: &&Interruption| each.done_at < at && each.times().is_at(minute);
        self.interruptions.iter().filter(is_due).collect()
    }

    /// The minutes when an interruption is due, or when a slot starts or ends: nothing depends on the others.
    pub fn moments(&self, from: i64, until: i64) -> HashSet<i64> {
        let mut before = None;
        let mut moments = HashSet::new();
        for minute in from / 60..=until / 60 {
            let local = self.station.local_minute(minute * 60);
            let slot = self.slots.iter().find(|slot| slot.hours().covers(local)).map(|slot| slot.id);
            let is_due = self.interruptions.iter().any(|each| each.times().is_at(local));
            if before.replace(slot) != Some(slot) || is_due {
                moments.insert(minute);
            }
        }
        moments
    }

    /// Whether a slot starts at this minute whatever plays.
    pub fn slot_cuts(&self, at: i64) -> bool {
        let slot = |at| {
            let minute = self.station.local_minute(at);
            self.slots.iter().find(|slot| slot.hours().covers(minute))
        };
        slot(at).is_some_and(|now| now.on_time && slot(at - 60).is_none_or(|before| before.id != now.id))
    }
}

/// Seconds from this time to what cuts the program next, when that is less than `most` away.
pub async fn next_cut(station: &Station, from: i64, most: i64) -> laravel::Result<Option<i64>> {
    let agenda = Agenda::load(station).await?;
    let mut minutes = (from / 60 + 1..=(from + most) / 60).map(|minute| minute * 60);
    let cuts =
        |minute: &i64| agenda.slot_cuts(*minute) || agenda.at(*minute).iter().any(|interruption| interruption.on_time);
    Ok(minutes.find(cuts).map(|minute| minute - from).filter(|room| *room < most))
}

async fn done(id: i64, at: i64) -> laravel::Result<()> {
    db::query!("UPDATE interruptions SET done_at = {at} WHERE id = {id}").update().await?;
    Ok(())
}

async fn miss(missed: &[Interruption], at: i64, reason: MissReason) -> laravel::Result<()> {
    for Interruption { id, station_id, name, .. } in missed {
        done(*id, at).await?;
        note(*station_id, name, reason, at).await?;
    }
    Ok(())
}

/// Remember what did not play.
pub async fn note(station_id: i64, name: &str, reason: MissReason, due_at: i64) -> laravel::Result<()> {
    tracing::info!(name, ?reason, "interruption missed");
    MissedInterruption::query().filter(MissedInterruption::due_at.lt(due_at - MEMORY)).delete().await?;
    create!(MissedInterruption { station_id, name, reason, due_at }).await?;
    Ok(())
}

/// Unix time of the next one, after what already happened.
pub fn next_at(interruption: &Interruption, station: &Station, now: i64) -> Option<i64> {
    let waits = interruption.times().waits(station.local_minute(now));
    let mut times = waits.into_iter().map(|wait| station.later(now, wait));
    times.find(|time| *time > interruption.done_at).filter(|_| interruption.active)
}

/// What the interruptions of the next minutes may play.
#[derive(Default)]
pub struct Soon {
    /// Tracks and playlists, with the Unix time of the first interruption that plays them.
    tracks: HashMap<i64, i64>,
    playlists: HashMap<i64, i64>,
}

impl Soon {
    /// Those of a station, or of all of them, in less than so many seconds.
    pub async fn load(station_id: Option<i64>, within: i64) -> laravel::Result<Self> {
        let now = now();
        let mut soon = Self::default();
        let stations =
            Station::query().when_some(station_id, |query, id| query.filter(Station::id.eq(id))).get().await?;
        let stations: HashMap<_, _> = stations.into_iter().map(|station| (station.id, station)).collect();
        for each in Interruption::query().filter(Interruption::active.eq(true)).get().await? {
            let Some(station) = stations.get(&each.station_id) else { continue };
            let Some(at) = next_at(&each, station, now).filter(|at| at - now < within) else { continue };
            let add = |known: &mut HashMap<_, _>, id| {
                known.entry(id).and_modify(|first: &mut i64| *first = at.min(*first)).or_insert(at);
            };
            [each.track_id, each.intro_id, each.outro_id, each.bed_id]
                .into_iter()
                .flatten()
                .for_each(|id| add(&mut soon.tracks, id));
            each.playlist_id.into_iter().for_each(|id| add(&mut soon.playlists, id));
        }
        Ok(soon)
    }

    pub fn playlist(&self, id: i64) -> Option<i64> {
        self.playlists.get(&id).copied()
    }

    /// Itself, or one of its playlists.
    pub async fn track(&self, id: i64) -> laravel::Result<Option<i64>> {
        let playlists = PlaylistTrack::query().filter(PlaylistTrack::track_id.eq(id)).get().await?;
        let playlists = playlists.into_iter().filter_map(|each| self.playlist(each.playlist_id));
        Ok(playlists.chain(self.tracks.get(&id).copied()).min())
    }
}

/// What an interruption plays.
pub enum Source {
    Files {
        track_id: Option<i64>,
        playlist_id: Option<i64>,
    },
    /// The ads of the moment. The intro and the outro do not count in the time they have.
    Ads {
        max_seconds: i64,
    },
}

impl Source {
    pub fn of(interruption: &Interruption) -> Self {
        let Interruption { track_id, playlist_id, ads, max_seconds, .. } = *interruption;
        if ads { Self::Ads { max_seconds: max_seconds.unwrap_or(0) } } else { Self::Files { track_id, playlist_id } }
    }
}

/// Every ad that can play, whatever its periods: those heard the longest ago first.
pub async fn ads(station_id: i64) -> laravel::Result<Vec<Track>> {
    Track::query()
        .filter(Track::station_id.eq(station_id) & Track::category.eq(Category::Ad) & Track::is_playable())
        .order_by(Track::chosen_at.asc())
        .order_by(Track::id.asc())
        .get()
        .await
}

/// The seven days to come.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "api.ts"))]
pub struct Outlook {
    /// How many times it happens.
    pub times: usize,
    /// How many of those have no file to play: gone, or out of their periods.
    pub empty: usize,
    /// With the ads of the moment: what would play the next time, if nothing changed until then.
    pub page: Option<AdBreak>,
    /// Titles of the ads that are too long to ever play in it.
    pub too_long: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "api.ts"))]
pub struct AdBreak {
    /// Titles of the ads.
    pub ads: Vec<String>,
    /// Of the ads alone, without the intro and the outro.
    pub duration_ms: i64,
}

pub async fn outlook(station: &Station, times: &Recurrence, source: &Source) -> laravel::Result<Outlook> {
    let now = now();
    let waits = times.waits(station.local_minute(now));
    let local: Vec<_> = waits.iter().map(|wait| station.local(station.later(now, *wait))).collect();
    match *source {
        Source::Files { track_id, playlist_id } => {
            #[derive(db::FromRow)]
            struct Row {
                category: Category,
                periods: db::Json<Vec<Period>>,
            }
            let rows = db::query!(
                "SELECT category, periods FROM tracks WHERE NOT missing AND error IS NULL
                 AND (id = {track_id} OR id IN (SELECT track_id FROM playlist_tracks WHERE playlist_id = {playlist_id}))"
            )
            .select_as::<Row>()
            .await?;
            let is_empty =
                |at: &&DateTime| !rows.iter().any(|row| !row.category.has_periods() || is_open(&row.periods, **at));
            let empty = local.iter().filter(is_empty).count();
            Ok(Outlook { times: local.len(), empty, ..Outlook::default() })
        }
        Source::Ads { max_seconds } => {
            let room = max_seconds * 1000;
            let (short, long): (Vec<_>, Vec<_>) =
                ads(station.id).await?.into_iter().partition(|ad| ad.played_ms() <= room);
            let is_empty = |at: &&DateTime| !short.iter().any(|ad| ad.is_open(**at));
            let page = local.first().map(|at| {
                let open: Vec<_> = short.iter().filter(|ad| ad.is_open(*at)).collect();
                let durations: Vec<_> = open.iter().map(|ad| ad.played_ms()).collect();
                let chosen = fill(&durations, room);
                AdBreak {
                    ads: chosen.iter().map(|index| open[*index].title.clone()).collect(),
                    duration_ms: chosen.iter().map(|index| durations[*index]).sum(),
                }
            });
            Ok(Outlook {
                times: local.len(),
                empty: local.iter().filter(is_empty).count(),
                page: page.filter(|page| !page.ads.is_empty()),
                too_long: long.into_iter().map(|ad| ad.title).collect(),
            })
        }
    }
}

impl Track {
    /// Whether it may start at this time, for its periods.
    pub fn is_open(&self, at: DateTime) -> bool {
        !self.category.has_periods() || is_open(&self.periods, at)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::autodj::Origin;
    use crate::models::{Playlist, StepMode};
    use fadrcast_engine::{EngineEvent, EngineStatus, Kind, Stream};
    use laravel::testing::prelude::*;
    use std::path::PathBuf;
    use std::sync::Mutex;
    use tokio::sync::{broadcast, watch};

    /// Notes what it is asked.
    #[derive(Default)]
    struct Notes(Mutex<Vec<String>>);

    #[async_trait::async_trait]
    impl Engine for Notes {
        async fn start(&self, _: Stream) -> fadrcast_core::Result<()> {
            Ok(())
        }
        async fn stop(&self) -> fadrcast_core::Result<()> {
            Ok(())
        }
        async fn skip(&self) -> fadrcast_core::Result<()> {
            Ok(())
        }
        fn cut(&self, at: i64) {
            self.0.lock().unwrap().push(format!("cut {}", at - TEN));
        }
        fn refresh(&self) {
            self.0.lock().unwrap().push("refresh".into());
        }
        fn status(&self) -> watch::Receiver<EngineStatus> {
            watch::channel(EngineStatus::default()).1
        }
        fn events(&self) -> broadcast::Receiver<EngineEvent> {
            broadcast::channel(1).1
        }
    }

    /// Monday 5 January 2026 at 10:00, in UTC.
    const TEN: i64 = 1_767_607_200;

    struct Lab {
        folder: PathBuf,
        planner: Planner,
        watch: Watch,
        engine: Notes,
        last: Option<u64>,
    }

    impl Lab {
        async fn new(name: &str) -> laravel::Result<Self> {
            let mut station = crate::testing::station().await?;
            laravel::model::update!(station { timezone: "UTC", crossfade: 3. }).await?;
            let folder = std::env::temp_dir().join(format!("fadrcast-interruptions-{name}-{}", std::process::id()));
            std::fs::create_dir_all(&folder)?;
            let planner = Planner::new(station.id, folder.clone());
            Ok(Self { folder, planner, watch: Watch::default(), engine: Notes::default(), last: None })
        }

        async fn track(&self, name: &str, category: Category) -> laravel::Result<i64> {
            std::fs::write(self.folder.join(name), "")?;
            let track = create!(Track {
                station_id: 1,
                path: name,
                title: name,
                category,
                duration_ms: 30_000,
                size: 0,
                modified_at: 0,
                fingerprint: name,
                added_at: 0,
            });
            Ok(track.await?.id)
        }

        async fn playlist(&self, tracks: &[i64]) -> laravel::Result<i64> {
            let id = create!(Playlist { station_id: 1, name: "Ads", category: Category::Ad }).await?.id;
            for (position, track_id) in tracks.iter().enumerate() {
                create!(PlaylistTrack { playlist_id: id, track_id: *track_id, position: position as i64 }).await?;
            }
            Ok(id)
        }

        /// The next one goes on air.
        async fn next(&mut self, cut: bool) -> laravel::Result<(String, f64)> {
            let item = self.planner.next(self.last, cut).await?.expect("something to play");
            self.last = Some(item.number);
            let origin = Origin::parse(&item.origin);
            assert_eq!(origin.interruption.is_some(), item.kind != Kind::Music, "{}", item.title);
            Ok((item.title, item.mix.seconds))
        }

        async fn titles(&mut self, count: usize) -> laravel::Result<Vec<String>> {
            let mut titles = Vec::new();
            for _ in 0..count {
                titles.push(self.next(false).await?.0);
            }
            Ok(titles)
        }

        /// What the engine is asked at this time, in seconds after ten.
        async fn tick(&mut self, at: i64, live: bool) -> laravel::Result<Vec<String>> {
            self.watch.tick(1, &mut self.planner, &self.engine, live, TEN + at).await?;
            Ok(std::mem::take(&mut self.engine.0.lock().unwrap()))
        }
    }

    const NOTHING: [&str; 0] = [];

    #[laravel::test(app = crate::testing::create)]
    async fn a_page_of_ads_passes_before_the_track_that_was_ready(_app: Application) -> laravel::Result<()> {
        let mut lab = Lab::new("page").await?;
        for name in ["song 1", "song 2", "song 3", "song 4"] {
            lab.track(name, Category::Music).await?;
        }
        let mut ads = Vec::new();
        for name in ["ad 1", "ad 2", "ad 3", "ad 4"] {
            ads.push(lab.track(name, Category::Ad).await?);
        }
        let (intro, outro) = (lab.track("intro", Category::Jingle).await?, lab.track("outro", Category::Jingle).await?);
        create!(Interruption {
            station_id: 1,
            name: "Page",
            days: vec![0],
            starts_at: 600,
            every: Some(1),
            until: Some(601),
            on_time: false,
            playlist_id: Some(lab.playlist(&ads).await?),
            count: 3,
            mode: StepMode::Sequential,
            intro_id: Some(intro),
            outro_id: Some(outro),
        })
        .await?;

        lab.titles(1).await?;
        // This one is ready: it does not go on air yet.
        let ready = lab.planner.next(lab.last, false).await?.expect("a song").title;
        assert_eq!(lab.tick(-1, false).await?, NOTHING, "it waits for the end of the track: no need to be early");
        assert_eq!(lab.tick(0, false).await?, ["refresh"]);
        assert_eq!(lab.tick(1, false).await?, NOTHING, "once is enough");
        assert_eq!(lab.titles(6).await?, ["intro", "ad 1", "ad 2", "ad 3", "outro", ready.as_str()]);
        lab.titles(1).await?;
        assert_eq!(lab.tick(60, false).await?, ["refresh"]);
        assert_eq!(lab.titles(5).await?, ["intro", "ad 4", "ad 1", "ad 2", "outro"], "in order, from one to the next");
        assert_eq!(lab.tick(120, false).await?, NOTHING);
        Ok(())
    }

    #[laravel::test(app = crate::testing::create)]
    async fn two_at_the_same_time_cut_the_program_once(_app: Application) -> laravel::Result<()> {
        let mut lab = Lab::new("cut").await?;
        lab.track("song", Category::Music).await?;
        for (position, name) in [(2, "news"), (1, "signal"), (0, "later")] {
            create!(Interruption {
                station_id: 1,
                name,
                days: vec![0],
                starts_at: 600,
                on_time: name != "later",
                track_id: Some(lab.track(name, Category::Podcast).await?),
                position,
            })
            .await?;
        }
        lab.titles(1).await?;
        lab.planner.next(lab.last, false).await?;
        lab.last = Some(2);
        lab.planner.next(lab.last, false).await?;
        assert_eq!(lab.planner.overlap(), 3, "the song on air is on its way for three seconds more");
        assert_eq!(lab.tick(-6, false).await?, NOTHING);
        assert_eq!(lab.tick(-5, false).await?, ["cut 0"]);
        assert_eq!(lab.tick(-4, false).await?, NOTHING);
        assert_eq!(lab.watch.cut_at, TEN);
        assert_eq!(lab.next(true).await?, ("signal".into(), 3.), "over all that is left of the song");
        assert_eq!(lab.titles(3).await?, ["news", "later", "song"]);
        Ok(())
    }

    #[laravel::test(app = crate::testing::create)]
    async fn what_cannot_play_is_noted_and_never_caught_up_too_late(_app: Application) -> laravel::Result<()> {
        let mut lab = Lab::new("missed").await?;
        lab.track("song", Category::Music).await?;
        let closed = lab.track("closed", Category::Ad).await?;
        let mut ad = Track::find_or_fail(closed).await?;
        let past = Period { ends_on: Some("2025-12-31".parse().unwrap()), ..Period::default() };
        laravel::model::update!(ad { periods: vec![past] }).await?;
        let intro = lab.track("intro", Category::Jingle).await?;
        let signal = lab.track("signal", Category::Jingle).await?;
        create!(Interruption {
            station_id: 1,
            name: "Closed",
            days: vec![0],
            starts_at: 600,
            track_id: Some(closed),
            intro_id: Some(intro),
        })
        .await?;
        create!(Interruption {
            station_id: 1,
            name: "Signal",
            days: vec![0],
            starts_at: 601,
            every: Some(1),
            until: Some(610),
            track_id: Some(signal),
        })
        .await?;
        let missed = async || -> laravel::Result<Vec<(String, MissReason, i64)>> {
            let missed = MissedInterruption::query().order_by(MissedInterruption::id.asc()).get().await?;
            Ok(missed.into_iter().map(|missed| (missed.name, missed.reason, missed.due_at - TEN)).collect())
        };
        lab.titles(1).await?;
        assert_eq!(lab.tick(0, false).await?, NOTHING, "not even the intro");
        assert_eq!(lab.titles(1).await?, ["song"]);
        assert_eq!(missed().await?, [("Closed".into(), MissReason::Empty, 0)]);
        assert_eq!(lab.tick(60, true).await?, NOTHING);
        assert_eq!(missed().await?[1..], [("Signal".into(), MissReason::Live, 60)]);

        // The server comes back at 10:06:30: only the last one is worth playing.
        lab.watch = Watch::default();
        assert_eq!(lab.tick(390, false).await?, ["cut 360"]);
        // It restarts at once: nothing plays twice.
        lab.watch = Watch::default();
        assert_eq!(lab.tick(395, false).await?, NOTHING);
        assert_eq!(lab.planner.dismiss(), ["Signal"]);
        // It comes back four minutes after the last time.
        lab.watch = Watch::default();
        assert_eq!(lab.tick(610 - 600 + 14 * 60, false).await?, NOTHING);
        Ok(())
    }

    #[laravel::test(app = crate::testing::create)]
    async fn the_outlook_counts_the_times_without_a_file(_app: Application) -> laravel::Result<()> {
        let lab = Lab::new("outlook").await?;
        let station = Station::find_or_fail(1).await?;
        let id = lab.track("ad", Category::Ad).await?;
        let mut ad = Track::find_or_fail(id).await?;
        let mondays = Period { days: vec![0], ..Period::default() };
        laravel::model::update!(ad { periods: vec![mondays] }).await?;
        let times = Recurrence { days: vec![0, 1, 2], starts_at: 600, repeat: Some((60, 660)) };
        let files = |track_id| Source::Files { track_id, playlist_id: None };
        let expected = |empty| Outlook { times: 6, empty, ..Outlook::default() };
        assert_eq!(outlook(&station, &times, &files(Some(id))).await?, expected(4));
        assert_eq!(outlook(&station, &times, &files(None)).await?, expected(6));

        // The ads of the moment, fifty seconds at most.
        let mut long = Track::find_or_fail(lab.track("long", Category::Ad).await?).await?;
        laravel::model::update!(long { duration_ms: 50_001 }).await?;
        let ads = |max_seconds| Source::Ads { max_seconds };
        let answer = outlook(&station, &times, &ads(50)).await?;
        assert_eq!((answer.times, answer.empty, answer.too_long), (6, 4, vec!["long".into()]));
        let everyday = Recurrence { days: (0..7).collect(), starts_at: 600, repeat: None };
        laravel::model::update!(ad { periods: Vec::<Period>::new() }).await?;
        let answer = outlook(&station, &everyday, &ads(50)).await?;
        assert_eq!(answer.page, Some(AdBreak { ads: vec!["ad".into()], duration_ms: 30_000 }));
        assert_eq!(outlook(&station, &everyday, &ads(29)).await?.empty, 7, "no room for anything");
        Ok(())
    }

    #[laravel::test(app = crate::testing::create)]
    async fn the_ads_of_the_moment_take_turns_in_the_time_they_have(_app: Application) -> laravel::Result<()> {
        let mut lab = Lab::new("turns").await?;
        lab.track("song", Category::Music).await?;
        for (name, seconds) in [("ad 1", 20), ("ad 2", 45), ("ad 3", 30), ("ad 4", 10), ("closed", 5)] {
            let mut ad = Track::find_or_fail(lab.track(name, Category::Ad).await?).await?;
            let past = Period { ends_on: Some("2025-12-31".parse().unwrap()), ..Period::default() };
            let periods = if name == "closed" { vec![past] } else { Vec::new() };
            laravel::model::update!(ad { duration_ms: seconds * 1000, periods }).await?;
        }
        let mut intro = Track::find_or_fail(lab.track("intro", Category::Jingle).await?).await?;
        laravel::model::update!(intro { duration_ms: 5000 }).await?;
        create!(Interruption {
            station_id: 1,
            name: "Page",
            days: vec![0],
            starts_at: 600,
            every: Some(1),
            until: Some(603),
            on_time: false,
            ads: true,
            // The intro does not count.
            max_seconds: Some(55),
            intro_id: Some(intro.id),
        })
        .await?;
        lab.titles(1).await?;
        assert_eq!(lab.tick(0, false).await?, ["refresh"]);
        // The second one would not fit in 55 seconds, and a shorter one takes its place.
        assert_eq!(lab.titles(4).await?, ["intro", "ad 1", "ad 3", "song"]);
        // Those that did not play come first now.
        assert_eq!(lab.tick(60, false).await?, ["refresh"]);
        assert_eq!(lab.titles(4).await?, ["intro", "ad 2", "ad 4", "song"]);
        // Two breaks in a row: the second one does not repeat the first.
        lab.tick(120, false).await?;
        lab.tick(180, false).await?;
        let titles = lab.titles(6).await?;
        let mut ads: Vec<_> = titles.iter().filter(|title| title.starts_with("ad")).collect();
        ads.sort();
        assert_eq!(ads, ["ad 1", "ad 2", "ad 3", "ad 4"], "{titles:?}");
        Ok(())
    }

    #[laravel::test(app = crate::testing::create)]
    async fn a_bed_goes_on_under_the_voices(_app: Application) -> laravel::Result<()> {
        let mut lab = Lab::new("bed").await?;
        lab.track("song", Category::Music).await?;
        let (intro, bed) = (lab.track("intro", Category::Jingle).await?, lab.track("bed", Category::Jingle).await?);
        let voices = [lab.track("voice 1", Category::Podcast).await?, lab.track("voice 2", Category::Podcast).await?];
        create!(Interruption {
            station_id: 1,
            name: "News",
            days: vec![0],
            starts_at: 600,
            every: Some(1),
            until: Some(602),
            on_time: false,
            playlist_id: Some(lab.playlist(&voices).await?),
            count: 2,
            mode: StepMode::Sequential,
            intro_id: Some(intro),
            bed_id: Some(bed),
            bed_below: 20,
        })
        .await?;
        lab.titles(1).await?;
        let beds = async |lab: &mut Lab, at: i64| -> laravel::Result<Vec<Option<(u64, f64)>>> {
            lab.tick(at, false).await?;
            let mut beds = Vec::new();
            for title in ["intro", "voice 1", "voice 2", "song"] {
                let item = lab.planner.next(lab.last, false).await?.expect("something to play");
                assert_eq!(item.title, title);
                lab.last = Some(item.number);
                beds.push(item.bed.map(|bed| (bed.number, bed.gain)));
            }
            Ok(beds)
        };
        let first = beds(&mut lab, 0).await?;
        let (number, gain) = first[1].expect("a bed");
        assert_eq!(first, [None, Some((number, -20.)), Some((number, -20.)), None], "one bed for all the voices");
        assert_eq!(gain, -20.);
        db::query!("UPDATE interruptions SET bed_around = 1").update().await?;
        let second = beds(&mut lab, 60).await?;
        assert!(second[0].is_some_and(|(again, _)| again != number), "it starts again each time");
        assert_eq!((second[0], second[3]), (second[2], None), "under the intro too");
        // It is heard alone first, before the intro or after it.
        for (around, wait, order) in [
            (1, 0, ["intro", "intro", "voice 1", "voice 2", "song"]),
            (0, 1, ["intro", "voice 1", "voice 1", "voice 2", "song"]),
        ] {
            db::query!("UPDATE interruptions SET bed_ahead = 4.5, bed_around = {around}, done_at = 0").update().await?;
            lab.watch = Watch::default();
            lab.tick(120, false).await?;
            let mut silent = Vec::new();
            for title in order {
                let item = lab.planner.next(lab.last, false).await?.expect("something to play");
                assert_eq!(item.title, title);
                lab.last = Some(item.number);
                silent.push(item.silent);
                assert_eq!(item.silent, item.ends_at == Some(4.5));
                assert!(!item.silent || item.bed.is_some());
            }
            assert_eq!(silent, [0, 1, 2, 3, 4].map(|place| place == wait));
        }
        // The voices do without it.
        std::fs::remove_file(lab.folder.join("bed"))?;
        db::query!("UPDATE interruptions SET done_at = 0").update().await?;
        lab.watch = Watch::default();
        assert_eq!(beds(&mut lab, 120).await?, [None; 4]);
        Ok(())
    }
}
