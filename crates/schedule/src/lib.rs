// SPDX-License-Identifier: AGPL-3.0-only
//! Decides what goes on air: weekly time slots, and the choice of the next track.

mod period;

pub use period::{Hours, Period, is_open};

use serde::{Deserialize, Serialize};
use std::collections::HashSet;

const DAY: u32 = 24 * 60;
const WEEK: u32 = 7 * DAY;

/// A playlist at a time of the week, in the local time of the station.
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

    /// Whether the slot is on air at this minute of the week, counted from Monday midnight.
    pub fn covers(&self, minute: u32) -> bool {
        self.days.iter().any(|day| {
            let start = u32::from(*day) * DAY + self.starts_at;
            (minute % WEEK + WEEK - start) % WEEK < self.duration()
        })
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

/// A track that could be next.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Candidate {
    pub track_id: i64,
    pub artist: Option<String>,
    /// When it was last chosen; `None` if never.
    pub chosen_at: Option<i64>,
}

/// Choose at random among the tracks heard the longest ago, avoiding the same artist twice in a row.
///
/// The two thirds heard most recently are left out: a track cannot come back too soon.
pub fn shuffle(mut candidates: Vec<Candidate>, last_artist: Option<&str>, random: u64) -> Option<i64> {
    candidates.sort_by_key(|candidate| candidate.chosen_at);
    let never_heard = candidates.iter().take_while(|candidate| candidate.chosen_at.is_none()).count();
    candidates.truncate(candidates.len().div_ceil(3).max(never_heard));
    let same_artist = |candidate: &Candidate| last_artist.is_some() && candidate.artist.as_deref() == last_artist;
    if candidates.iter().any(|candidate| !same_artist(candidate)) {
        candidates.retain(|candidate| !same_artist(candidate));
    }
    let index = random.checked_rem(candidates.len() as u64)?;
    Some(candidates[index as usize].track_id)
}

/// Whether it is time for a jingle.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JingleRule {
    Never,
    EveryTracks(i64),
    EveryMinutes(i64),
}

impl JingleRule {
    /// `tracks` and `seconds` went by since the last jingle.
    pub fn is_due(self, tracks: i64, seconds: i64) -> bool {
        match self {
            Self::Never => false,
            Self::EveryTracks(every) => tracks >= every.max(1),
            // Two jingles in a row make no sense, even when the music between them is short.
            Self::EveryMinutes(every) => tracks > 0 && seconds >= every.max(1) * 60,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn slot(days: &[u8], starts_at: u32, ends_at: u32) -> Slot {
        Slot { days: days.into(), starts_at, ends_at }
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
        assert!(night.covers(minute_of_week(0, 1, 59)));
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
        Candidate { track_id, artist: Some(artist.into()), chosen_at }
    }

    #[test]
    fn recent_tracks_wait_for_their_turn() {
        let candidates: Vec<_> = (0..9).map(|n| candidate(n, "", Some(100 - n))).collect();
        let chosen: HashSet<_> = (0..50).filter_map(|random| shuffle(candidates.clone(), None, random)).collect();
        assert_eq!(chosen, HashSet::from([6, 7, 8]));
    }

    #[test]
    fn new_tracks_come_first_and_artists_alternate() {
        let candidates = vec![candidate(1, "a", None), candidate(2, "b", None), candidate(3, "c", Some(1))];
        assert!((0..9).all(|random| shuffle(candidates.clone(), Some("a"), random) == Some(2)));
        assert_eq!(shuffle(vec![candidate(1, "a", Some(1))], Some("a"), 5), Some(1), "better the same than nothing");
        assert_eq!(shuffle(Vec::new(), None, 5), None);
    }

    #[test]
    fn jingles_come_at_their_rate() {
        assert!(!JingleRule::Never.is_due(100, 100_000));
        assert!(!JingleRule::EveryTracks(3).is_due(2, 0));
        assert!(JingleRule::EveryTracks(3).is_due(3, 0));
        assert!(!JingleRule::EveryMinutes(10).is_due(0, 900));
        assert!(JingleRule::EveryMinutes(10).is_due(1, 600));
    }
}
