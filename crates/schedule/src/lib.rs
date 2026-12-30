// SPDX-License-Identifier: AGPL-3.0-only
//! Decides what goes on air: weekly time slots, and the choice of the next track.

mod period;
mod recurrence;

pub use period::{Hours, Period, is_open};
pub use recurrence::Recurrence;

use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

const DAY: u32 = 24 * 60;
const WEEK: u32 = 7 * DAY;

/// A program at a time of the week, in the local time of the station.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Slot {
    /// Days it starts on, from 0 (Monday) to 6 (Sunday).
    pub days: Vec<u8>,
    /// Minutes since midnight.
    pub starts_at: u32,
    /// Minutes since midnight. At or before the start: the next day.
    pub ends_at: u32,
}

impl Slot {
    /// Each day once, and times that exist.
    pub fn is_valid(&self) -> bool {
        let distinct: HashSet<_> = self.days.iter().filter(|day| **day < 7).collect();
        !distinct.is_empty() && distinct.len() == self.days.len() && self.starts_at < DAY && self.ends_at <= DAY
    }

    pub fn duration(&self) -> u32 {
        minutes_between(self.starts_at, self.ends_at)
    }

    /// Minutes since it started, when the slot is on air at this minute of the week, counted from Monday midnight.
    pub fn since(&self, minute: u32) -> Option<u32> {
        let since = |day: &u8| (minute % WEEK + WEEK - u32::from(*day) * DAY - self.starts_at) % WEEK;
        self.days.iter().map(since).find(|since| *since < self.duration())
    }

    pub fn covers(&self, minute: u32) -> bool {
        self.since(minute).is_some()
    }

    pub fn overlaps(&self, other: &Self) -> bool {
        // Two intervals of a circle meet when one contains the start of the other.
        let contains_a_start =
            |a: &Self, b: &Self| b.days.iter().any(|day| a.covers(u32::from(*day) * DAY + b.starts_at));
        contains_a_start(self, other) || contains_a_start(other, self)
    }
}

/// From a time of the day to another one, which is on the next day if it is not after.
fn minutes_between(starts_at: u32, ends_at: u32) -> u32 {
    // Midnight is both 0 and 24:00.
    match (ends_at % DAY + DAY - starts_at) % DAY {
        0 => DAY,
        minutes => minutes,
    }
}

pub fn minute_of_week(day: u8, hour: u32, minute: u32) -> u32 {
    u32::from(day) * DAY + hour * 60 + minute
}

/// Which of these fit together in `room`, taken in order: one that is too long leaves its place to a shorter one.
pub fn fill(durations: &[i64], mut room: i64) -> Vec<usize> {
    let mut chosen = Vec::new();
    for (index, duration) in durations.iter().enumerate() {
        if *duration <= room {
            room -= duration;
            chosen.push(index);
        }
    }
    chosen
}

/// A track that could be next.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Candidate {
    pub track_id: i64,
    pub title: String,
    pub artist: Option<String>,
    /// The only one that a [`Spacing`] is about.
    pub is_music: bool,
    /// When it was last chosen; `None` if never.
    pub chosen_at: Option<i64>,
    pub duration_ms: i64,
}

/// How the same name is written in another file. Nothing when there is none: two unknown artists are not the same one.
fn key(name: &str) -> Option<String> {
    let name = name.trim().to_lowercase();
    (!name.is_empty()).then_some(name)
}

/// How many different titles and artists there are among these. One that is not named is like no other.
pub fn variety<'a>(tracks: impl IntoIterator<Item = (&'a str, Option<&'a str>)>) -> (usize, usize) {
    let (mut unknown_titles, mut unknown_artists) = (0, 0);
    let (mut titles, mut artists) = (HashSet::new(), HashSet::new());
    for (title, artist) in tracks {
        let artist = artist.and_then(key);
        match key(title).zip(artist.clone()) {
            Some(title) => _ = titles.insert(title),
            None => unknown_titles += 1,
        }
        match artist {
            Some(artist) => _ = artists.insert(artist),
            None => unknown_artists += 1,
        }
    }
    (titles.len() + unknown_titles, artists.len() + unknown_artists)
}

/// A piece of music that went on air, or is about to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Heard {
    pub track_id: i64,
    pub title: String,
    pub artist: Option<String>,
    /// When it started.
    pub at: i64,
}

/// How long music stays away before it may start again, in seconds. 0: as long as it takes for the others to play.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Spacing {
    pub artist: i64,
    /// The same file, or another one with the same title by the same artist.
    pub title: i64,
    /// When the track to choose starts.
    pub at: i64,
    /// Since the longest of the two, whatever playlist it came from.
    pub heard: Vec<Heard>,
}

/// What is left of the gaps of a [`Spacing`] that shrank for lack of music, in seconds. Nothing: it was kept.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS), ts(export_to = "api.ts"))]
pub struct Eased {
    pub artist: Option<i64>,
    pub title: Option<i64>,
}

/// The track that comes out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Pick {
    pub track_id: i64,
    /// The gaps had to shrink for it.
    pub eased: Option<Eased>,
}

impl Spacing {
    /// Which ones stayed away long enough. When there are none, the gaps shrink a quarter at a time, that of the
    /// artist first: anything is better than a silence.
    fn allows(&self, candidates: &[Candidate]) -> (Vec<bool>, Option<Eased>) {
        let song = |title: &str, artist: &Option<String>| key(title).zip(artist.as_deref().and_then(key));
        let (mut artists, mut songs, mut files) = (HashMap::new(), HashMap::new(), HashMap::new());
        for Heard { track_id, title, artist, at } in &self.heard {
            let at = *at;
            let last = |time: &mut i64| *time = at.max(*time);
            files.entry(*track_id).and_modify(last).or_insert(at);
            if let Some(artist) = artist.as_deref().and_then(key) {
                artists.entry(artist).and_modify(last).or_insert(at);
            }
            if let Some(song) = song(title, artist) {
                songs.entry(song).and_modify(last).or_insert(at);
            }
        }
        // How long ago each one was heard, and its artist.
        let since = |candidate: &Candidate| {
            let ago = |last: Option<i64>| last.map_or(i64::MAX, |last| self.at.saturating_sub(last));
            let artist = candidate.artist.as_deref().and_then(key).and_then(|artist| artists.get(&artist).copied());
            let title = song(&candidate.title, &candidate.artist).and_then(|song| songs.get(&song).copied());
            let title = title.max(files.get(&candidate.track_id).copied()).max(candidate.chosen_at);
            if candidate.is_music { (ago(title), ago(artist)) } else { (i64::MAX, i64::MAX) }
        };
        let since: Vec<_> = candidates.iter().map(since).collect();
        let is_enough = |ago: i64, gap: i64, quarters: i64| quarters == 0 || gap == 0 || ago >= gap * quarters / 4;
        for (for_title, for_artist) in (0..=4).rev().flat_map(|title| (0..=4).rev().map(move |artist| (title, artist)))
        {
            let kept = |(title, artist): &(i64, i64)| {
                is_enough(*title, self.title, for_title) && is_enough(*artist, self.artist, for_artist)
            };
            if since.iter().any(kept) {
                let left = |gap: i64, quarters: i64| (gap > 0 && quarters < 4).then_some(gap * quarters / 4);
                let eased = Eased { artist: left(self.artist, for_artist), title: left(self.title, for_title) };
                return (since.iter().map(kept).collect(), Some(eased).filter(|eased| *eased != Eased::default()));
            }
        }
        (Vec::new(), None)
    }
}

/// Choose at random among the tracks heard the longest ago, avoiding the same artist twice in a row.
///
/// The two thirds heard most recently are left out: a track cannot come back too soon. When the `spacing` allows nothing
/// else, the same goes for what it allows. With a `room`, in milliseconds,
/// none of those left may be short enough: better nothing than the same few short ones over and over.
pub fn shuffle(
    mut candidates: Vec<Candidate>,
    last_artist: Option<&str>,
    room: Option<i64>,
    spacing: Option<&Spacing>,
    random: u64,
) -> Option<Pick> {
    candidates.sort_by_key(|candidate| candidate.chosen_at);
    let never_heard = candidates.iter().take_while(|candidate| candidate.chosen_at.is_none()).count();
    let (allowed, eased) =
        spacing.map_or_else(|| (vec![true; candidates.len()], None), |spacing| spacing.allows(&candidates));
    let mut others = candidates.split_off(candidates.len().div_ceil(3).max(never_heard));
    let mut allowed = allowed.into_iter();
    candidates.retain(|_| allowed.next() == Some(true));
    if candidates.is_empty() {
        others.retain(|_| allowed.next() == Some(true));
        others.truncate(others.len().div_ceil(3));
        candidates = others;
    }
    let last_artist = last_artist.and_then(key);
    let same_artist =
        |candidate: &Candidate| last_artist.is_some() && candidate.artist.as_deref().and_then(key) == last_artist;
    if candidates.iter().any(|candidate| !same_artist(candidate)) {
        candidates.retain(|candidate| !same_artist(candidate));
    }
    candidates.retain(|candidate| room.is_none_or(|room| candidate.duration_ms <= room));
    let index = random.checked_rem(candidates.len() as u64)?;
    Some(Pick { track_id: candidates[index as usize].track_id, eased })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn slot(days: &[u8], starts_at: u32, ends_at: u32) -> Slot {
        Slot { days: days.into(), starts_at, ends_at }
    }

    fn one(candidates: &[Candidate], last_artist: Option<&str>, spacing: Option<&Spacing>, random: u64) -> Option<i64> {
        shuffle(candidates.to_vec(), last_artist, None, spacing, random).map(|pick| pick.track_id)
    }

    #[test]
    fn a_long_one_leaves_its_place_to_a_shorter_one() {
        assert_eq!(fill(&[20, 45, 30, 10], 55), [0, 2]);
        assert_eq!(fill(&[60, 20], 55), [1]);
        assert_eq!(fill(&[60], 55), [0; 0]);
        assert_eq!(fill(&[10], -5), [0; 0]);
    }

    #[test]
    fn a_slot_covers_its_hours_and_only_its_days() {
        let morning = slot(&[0, 4], 6 * 60, 9 * 60);
        assert!(morning.covers(minute_of_week(0, 6, 0)));
        assert!(morning.covers(minute_of_week(4, 8, 59)));
        assert!(!morning.covers(minute_of_week(0, 9, 0)));
        assert!(!morning.covers(minute_of_week(1, 7, 0)));
    }

    #[test]
    fn a_slot_goes_past_midnight_even_at_the_end_of_the_week() {
        let night = slot(&[6], 22 * 60, 2 * 60);
        assert!(night.covers(minute_of_week(6, 23, 0)));
        assert_eq!(night.since(minute_of_week(0, 1, 59)), Some(239));
        assert!(!night.covers(minute_of_week(0, 2, 0)));
        assert_eq!(slot(&[0], 0, 24 * 60).duration(), 24 * 60);
        assert_eq!(slot(&[0], 60, 0).duration(), 23 * 60);
    }

    #[test]
    fn a_slot_needs_days_and_hours_that_exist() {
        assert!(slot(&[0, 6], 0, 24 * 60).is_valid());
        for wrong in [slot(&[], 0, 60), slot(&[7], 0, 60), slot(&[1, 1], 0, 60), slot(&[1], 24 * 60, 60)] {
            assert!(!wrong.is_valid(), "{wrong:?}");
        }
    }

    #[test]
    fn finds_overlaps_across_days() {
        let night = slot(&[6], 22 * 60, 2 * 60);
        assert!(night.overlaps(&slot(&[0], 60, 3 * 60)));
        assert!(!night.overlaps(&slot(&[0], 2 * 60, 3 * 60)), "one ends when the other starts");
        assert!(slot(&[0, 1], 0, 0).overlaps(&slot(&[1], 600, 660)));
        assert!(!slot(&[0], 0, 0).overlaps(&slot(&[1], 0, 0)));
    }

    fn candidate(track_id: i64, artist: &str, chosen_at: Option<i64>) -> Candidate {
        let (title, artist) = (format!("Title {track_id}"), Some(artist.into()));
        Candidate { track_id, title, artist, is_music: true, chosen_at, duration_ms: track_id * 1000 }
    }

    #[test]
    fn recent_tracks_wait_for_their_turn() {
        let candidates: Vec<_> = (0..9).map(|n| candidate(n, "", Some(100 - n))).collect();
        let chosen: HashSet<_> = (0..50).filter_map(|random| one(&candidates, None, None, random)).collect();
        assert_eq!(chosen, HashSet::from([6, 7, 8]));
    }

    #[test]
    fn new_tracks_come_first_and_artists_alternate() {
        let candidates = vec![candidate(1, "a", None), candidate(2, "b", None), candidate(3, "c", Some(1))];
        assert!((0..9).all(|random| one(&candidates, Some("a"), None, random) == Some(2)));
        assert_eq!(one(&[candidate(1, "a", Some(1))], Some("a"), None, 5), Some(1), "better the same than nothing");
        assert_eq!(one(&[], None, None, 5), None);
    }

    fn heard(candidate: &Candidate, at: i64) -> Heard {
        let Candidate { track_id, title, artist, .. } = candidate.clone();
        Heard { track_id, title, artist, at }
    }

    /// All that may come out, in order.
    fn chosen(candidates: &[Candidate], spacing: &Spacing) -> Vec<i64> {
        let mut chosen: Vec<_> = (0..60).filter_map(|random| one(candidates, None, Some(spacing), random)).collect();
        chosen.sort_unstable();
        chosen.dedup();
        chosen
    }

    #[test]
    fn an_artist_stays_away_whatever_playlist_it_comes_from() {
        let elsewhere = candidate(9, " Björk ", None);
        let candidates = [candidate(1, "björk", None), candidate(2, "b", None), candidate(3, "BJÖRK", None)];
        let mut spacing = Spacing { artist: 3600, title: 0, at: 10_000, heard: vec![heard(&elsewhere, 6401)] };
        assert_eq!(chosen(&candidates, &spacing), [2]);
        spacing.at += 1;
        assert_eq!(chosen(&candidates, &spacing), [1, 2, 3], "one hour from start to start");
        spacing.artist = 0;
        assert_eq!(chosen(&candidates, &spacing), [1, 2, 3]);
    }

    #[test]
    fn an_artist_may_be_out_of_the_third_heard_longest_ago() {
        let candidates: Vec<_> = (1..=9).map(|n| candidate(n, if n <= 6 { "a" } else { "b" }, Some(n * 10))).collect();
        let mut spacing = Spacing { artist: 3600, title: 0, at: 1000, heard: vec![heard(&candidates[5], 900)] };
        assert_eq!(chosen(&candidates, &spacing), [7]);
        spacing.artist = 0;
        assert_eq!(chosen(&candidates, &spacing), [1, 2, 3], "as without a gap");
    }

    #[test]
    fn a_title_stays_away_in_all_its_files() {
        let mut candidates = vec![candidate(1, "a", Some(9000)), candidate(2, "a", None), candidate(3, "b", None)];
        candidates[1].title = " title 1".into();
        candidates[2].title = "Title 1".into();
        let spacing = Spacing { artist: 0, title: 3600, at: 10_000, heard: vec![heard(&candidates[0], 9000)] };
        assert_eq!(chosen(&candidates, &spacing), [3], "someone else wrote another one with that title");
    }

    #[test]
    fn unknown_artists_are_not_the_same_one() {
        let mut candidates = vec![candidate(1, "", None), candidate(2, "  ", None), candidate(3, "b", None)];
        candidates.push(Candidate { artist: None, ..candidate(4, "", None) });
        let played = candidates.iter().map(|candidate| heard(candidate, 9999)).skip(1).collect();
        let spacing = Spacing { artist: 3600, title: 0, at: 10_000, heard: played };
        assert_eq!(chosen(&candidates, &spacing), [1, 2, 4]);
        assert_eq!((0..9).filter_map(|n| one(&candidates, Some(" "), None, n)).count(), 9);
        assert!((0..9).any(|n| one(&candidates, Some(" "), None, n) == Some(1)));
    }

    #[test]
    fn counts_what_is_different() {
        let tracks = [("Joga", Some("Björk")), ("joga ", Some("BJÖRK")), ("Joga", None), ("Hunter", Some("Björk"))];
        assert_eq!(variety(tracks), (3, 2));
        assert_eq!(variety([("Untitled", None), ("Untitled", Some(" "))]), (2, 2));
    }

    #[test]
    fn gaps_shrink_rather_than_leave_a_silence() {
        // Title 1 was heard 50 minutes ago and title 2 forty minutes ago, both by someone heard just now.
        let candidates = [candidate(1, "a", Some(7000)), candidate(2, "a", Some(7600))];
        let last = heard(&candidate(9, "a", None), 9990);
        let mut spacing = Spacing { artist: 3600, title: 3600, at: 10_000, heard: vec![last] };
        assert_eq!(chosen(&candidates, &spacing), [1], "three quarters of an hour is enough");
        spacing.title = 2700;
        assert_eq!(chosen(&candidates, &spacing), [1], "the gap of the artist goes first");
        spacing.title = 360_000;
        assert_eq!(chosen(&candidates, &spacing), [1], "the one heard longest ago");

        let other = candidate(3, "b", Some(9000));
        let candidates = [&candidates[..], &[other]].concat();
        assert_eq!(chosen(&candidates, &spacing), [3], "that of the artist holds when no title can");
        spacing.title = 3000;
        assert_eq!(chosen(&candidates, &spacing), [1], "a title that waited long enough comes before another artist");

        let eased = |spacing: &Spacing| shuffle(candidates.clone(), None, None, Some(spacing), 0).unwrap().eased;
        assert_eq!(eased(&spacing), Some(Eased { artist: Some(0), title: None }), "and it says so");
        spacing.artist = 0;
        assert_eq!(eased(&spacing), None);
    }

    #[test]
    fn a_gap_is_for_music() {
        let jingles: Vec<_> =
            (1..=3).map(|n| Candidate { is_music: false, ..candidate(n, "Radio", Some(n)) }).collect();
        let played = jingles.iter().map(|jingle| heard(jingle, 9)).collect();
        assert_eq!(chosen(&jingles, &Spacing { artist: 3600, title: 3600, at: 10, heard: played }), [1]);
    }
}
