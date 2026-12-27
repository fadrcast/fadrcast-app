// SPDX-License-Identifier: AGPL-3.0-only
//! When something happens in the week, once a day or several times.

use crate::{DAY, WEEK};
use std::collections::HashSet;

/// Times of the week, in the local time of the station.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Recurrence {
    /// Days it starts on, from 0 (Monday) to 6 (Sunday).
    pub days: Vec<u8>,
    /// Minutes since midnight.
    pub starts_at: u32,
    /// Minutes between two times, and the last minute of the day when it may happen. Before the start: the next day.
    pub repeat: Option<(u32, u32)>,
}

impl Recurrence {
    /// Each day once, and times that exist.
    pub fn is_valid(&self) -> bool {
        let distinct: HashSet<_> = self.days.iter().filter(|day| **day < 7).collect();
        let repeat = self.repeat.is_none_or(|(every, until)| every > 0 && until < DAY);
        !distinct.is_empty() && distinct.len() == self.days.len() && self.starts_at < DAY && repeat
    }

    /// Minutes after the first time of a day, for each time that follows it.
    fn offsets(&self) -> impl Iterator<Item = u32> + Clone {
        let (every, last) = match self.repeat {
            Some((every, until)) => (every.max(1), (until + DAY - self.starts_at) % DAY),
            None => (1, 0),
        };
        (0..=last).step_by(every as usize)
    }

    /// Every time of a week, as minutes since Monday midnight, in no order.
    pub fn times(&self) -> impl Iterator<Item = u32> {
        let offsets = self.offsets();
        self.days.iter().flat_map(move |day| {
            let first = u32::from(*day) * DAY + self.starts_at;
            offsets.clone().map(move |offset| (first + offset) % WEEK)
        })
    }

    /// Whether it happens at this minute of the week.
    pub fn is_at(&self, minute: u32) -> bool {
        self.times().any(|time| time == minute % WEEK)
    }

    /// Minutes to wait from this minute of the week, for each time of the seven days that follow it, in order.
    pub fn waits(&self, minute: u32) -> Vec<u32> {
        // A time that is now comes back in a week.
        let mut waits: Vec<_> = self.times().map(|time| (time + WEEK - minute % WEEK - 1) % WEEK + 1).collect();
        waits.sort_unstable();
        waits.dedup();
        waits
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(day: u32, hour: u32, minute: u32) -> u32 {
        day * DAY + hour * 60 + minute
    }

    #[test]
    fn it_happens_once_a_day() {
        let noon = Recurrence { days: vec![0, 6], starts_at: 12 * 60, repeat: None };
        assert!(noon.is_at(at(0, 12, 0)) && noon.is_at(at(6, 12, 0)));
        assert!(!noon.is_at(at(1, 12, 0)) && !noon.is_at(at(0, 12, 1)));
        assert_eq!(noon.waits(at(6, 11, 59)), [1, 1 + DAY]);
        assert_eq!(noon.waits(at(0, 12, 0)), [6 * DAY, 7 * DAY], "now has passed");
    }

    #[test]
    fn it_repeats_until_the_last_time_included() {
        let mornings = Recurrence { days: vec![4], starts_at: 7 * 60 + 10, repeat: Some((20, 8 * 60 + 10)) };
        let times: Vec<_> = (0..WEEK).filter(|minute| mornings.is_at(*minute)).collect();
        assert_eq!(times, [at(4, 7, 10), at(4, 7, 30), at(4, 7, 50), at(4, 8, 10)]);
    }

    #[test]
    fn it_goes_past_midnight_and_past_sunday() {
        let night = Recurrence { days: vec![6], starts_at: 23 * 60, repeat: Some((60, 60)) };
        assert!(night.is_at(at(6, 23, 0)) && night.is_at(at(0, 0, 0)) && night.is_at(at(0, 1, 0)));
        assert!(!night.is_at(at(0, 2, 0)) && !night.is_at(at(6, 1, 0)));
    }

    #[test]
    fn nonsense_is_refused() {
        let valid = Recurrence { days: vec![1], starts_at: 0, repeat: Some((1, DAY - 1)) };
        assert!(valid.is_valid());
        assert!(!Recurrence { days: vec![], ..valid.clone() }.is_valid());
        assert!(!Recurrence { days: vec![1, 1], ..valid.clone() }.is_valid());
        assert!(!Recurrence { repeat: Some((0, 5)), ..valid.clone() }.is_valid());
        assert!(!Recurrence { starts_at: DAY, ..valid }.is_valid());
    }
}
