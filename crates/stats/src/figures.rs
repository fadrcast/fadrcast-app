// SPDX-License-Identifier: AGPL-3.0-only
//! How many people listen, when, and for how long.

use crate::listens::{Ending, Listen};
use std::collections::HashSet;

/// Minutes after which the people still there are counted.
pub const RETENTION: [i64; 5] = [1, 5, 15, 30, 60];

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Figures {
    /// Different people who listened, even if they had started before.
    pub listeners: i64,
    /// Listenings that started.
    pub listens: i64,
    /// Listening time of everyone, in seconds.
    pub seconds: i64,
    /// Length of the listenings that started, in seconds. The few who stay all night weigh on it.
    pub mean: Option<i64>,
    /// Half of the listenings last longer. Unknown as long as more than half are not over.
    pub median: Option<i64>,
    /// Most people at the same time.
    pub peak: i64,
}

pub fn figures(listens: &[Listen], from: i64, to: i64) -> Figures {
    let active = || listens.iter().filter(|listen| listen.within(from, to) > 0);
    let started: Vec<_> = listens.iter().filter(|listen| (from..to).contains(&listen.start)).collect();
    let total: i64 = started.iter().map(|listen| listen.duration()).sum();
    Figures {
        listeners: active().map(|listen| listen.listener).collect::<HashSet<_>>().len() as i64,
        listens: started.len() as i64,
        seconds: active().map(|listen| listen.within(from, to)).sum(),
        mean: (!started.is_empty()).then(|| total / started.len() as i64),
        median: Survival::of(started).median(),
        peak: peak(active().map(|listen| (listen.start.max(from), listen.end.min(to))).collect()),
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Hour {
    pub listens: i64,
    pub seconds: i64,
    pub peak: i64,
}

/// `bounds` holds the start of each hour, sorted, then the end of the last one.
pub fn hours(listens: &[Listen], bounds: &[i64]) -> Vec<Hour> {
    let count = bounds.len().saturating_sub(1);
    let mut hours = vec![Hour::default(); count];
    let mut present: Vec<Vec<(i64, i64)>> = vec![Vec::new(); count];
    for listen in listens {
        let first = bounds.partition_point(|bound| *bound <= listen.start).saturating_sub(1);
        for index in first..count {
            let (from, to) = (bounds[index], bounds[index + 1]);
            if from >= listen.end {
                break;
            }
            hours[index].listens += i64::from((from..to).contains(&listen.start));
            hours[index].seconds += listen.within(from, to);
            present[index].push((listen.start.max(from), listen.end.min(to)));
        }
    }
    for (hour, present) in hours.iter_mut().zip(present) {
        hour.peak = peak(present);
    }
    hours
}

/// Most connections at the same time in each step. `bounds` holds the start of each one, sorted, then the end of the
/// last one.
pub fn crowd(connections: &[(i64, i64)], bounds: &[i64]) -> Vec<i64> {
    let present = |from: i64, to: i64| {
        let inside = connections.iter().filter(move |(start, end)| *start < to && *end >= from);
        inside.map(|(start, end)| (*start, *end)).collect()
    };
    bounds.windows(2).map(|step| peak(present(step[0], step[1]))).collect()
}

/// Most periods at the same time.
fn peak(periods: Vec<(i64, i64)>) -> i64 {
    let mut changes: Vec<_> = periods.into_iter().flat_map(|(start, end)| [(start, 1), (end, -1)]).collect();
    // Departures first: whoever comes when another leaves takes their place.
    changes.sort_unstable();
    let (mut present, mut most) = (0, 0);
    for (_, change) in changes {
        present += change;
        most = most.max(present);
    }
    most
}

/// Share of the listenings that last at least a given time. Listenings that did not end by a choice of the person
/// count up to their end, and say nothing about what follows (Kaplan-Meier estimator).
pub struct Survival {
    /// Duration, and share of those still there just after it.
    steps: Vec<(i64, f64)>,
    longest: i64,
}

impl Survival {
    pub fn of<'a>(listens: impl IntoIterator<Item = &'a Listen>) -> Self {
        let mut ends: Vec<_> =
            listens.into_iter().map(|listen| (listen.duration(), listen.ending == Ending::Left)).collect();
        ends.sort_unstable();
        let (mut present, mut share) = (ends.len(), 1.);
        let mut steps = Vec::new();
        for same in ends.chunk_by(|a, b| a.0 == b.0) {
            let left = same.iter().filter(|(_, left)| *left).count();
            if left > 0 {
                share *= 1. - left as f64 / present as f64;
                steps.push((same[0].0, share));
            }
            present -= same.len();
        }
        Self { steps, longest: ends.last().map_or(0, |(duration, _)| *duration) }
    }

    /// Unknown when no listening went that far without ending.
    pub fn share_after(&self, seconds: i64) -> Option<f64> {
        let passed = self.steps.partition_point(|(duration, _)| *duration <= seconds);
        let share = passed.checked_sub(1).map_or(1., |last| self.steps[last].1);
        (self.longest >= seconds && self.longest > 0 || share == 0.).then_some(share)
    }

    pub fn median(&self) -> Option<i64> {
        self.steps.iter().find(|(_, share)| *share <= 0.5).map(|(duration, _)| *duration)
    }

    /// At each of the `RETENTION` minutes.
    pub fn retention(&self) -> [Option<f64>; RETENTION.len()] {
        RETENTION.map(|minutes| self.share_after(minutes * 60))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_crowd_is_counted_at_its_largest() {
        // Two people one after the other, one who stays, and one who only crosses the second step.
        let connections = [(0, 40), (40, 90), (10, 300), (110, 120)];
        assert_eq!(crowd(&connections, &[0, 100, 200, 300, 400]), [2, 2, 1, 1]);
        assert_eq!(crowd(&[], &[0, 100]), [0]);
    }

    const HOUR: i64 = 3600;

    fn listen(listener: u32, start: i64, end: i64, ending: Ending) -> Listen {
        Listen { listener, country: None, start, end, ending }
    }

    #[test]
    fn uniques_do_not_add_up_from_one_period_to_a_longer_one() {
        // The first person comes on both days, the second stays past midnight, the third comes on the second day.
        let day = 24 * HOUR;
        let listens = [
            listen(1, HOUR, 2 * HOUR, Ending::Left),
            listen(1, day + HOUR, day + 2 * HOUR, Ending::Left),
            listen(2, day - HOUR, day + HOUR, Ending::Left),
            listen(3, day + 5 * HOUR, day + 6 * HOUR, Ending::Left),
        ];
        let (first, second, both) =
            (figures(&listens, 0, day), figures(&listens, day, 2 * day), figures(&listens, 0, 2 * day));
        assert_eq!([first.listeners, second.listeners, both.listeners], [2, 3, 3]);
        assert_eq!([first.listens, second.listens, both.listens], [2, 2, 4]);
        assert_eq!([first.seconds, second.seconds, both.seconds], [2 * HOUR, 3 * HOUR, 5 * HOUR]);
    }

    #[test]
    fn a_night_with_the_radio_on_moves_the_mean_and_not_the_median() {
        let mut listens: Vec<_> = (1..=4).map(|minutes| listen(1, 0, minutes * 60, Ending::Left)).collect();
        listens.push(listen(2, 0, 10 * HOUR, Ending::Left));
        let figures = figures(&listens, 0, 24 * HOUR);
        assert_eq!((figures.median, figures.mean), (Some(180), Some((36_000 + 600) / 5)));
    }

    #[test]
    fn hours_count_people_at_the_same_time_not_connections() {
        let listens = [
            listen(1, 0, HOUR + 1800, Ending::Left),
            listen(2, 600, 1200, Ending::Left),
            listen(3, 1200, 1800, Ending::Left),
        ];
        assert_eq!(
            hours(&listens, &[0, HOUR, 2 * HOUR, 3 * HOUR]),
            [
                Hour { listens: 3, seconds: HOUR + 1200, peak: 2 },
                Hour { listens: 0, seconds: 1800, peak: 1 },
                Hour::default(),
            ]
        );
    }

    #[test]
    fn those_who_did_not_leave_are_not_departures() {
        // Out of four, one leaves after 2 minutes; the stream stops for another after 3; one leaves after 20.
        let listens = [
            listen(1, 0, 120, Ending::Left),
            listen(2, 0, 180, Ending::Interrupted),
            listen(3, 0, 1200, Ending::Left),
            listen(4, 0, 1500, Ending::Ongoing),
        ];
        let survival = Survival::of(&listens);
        assert_eq!(survival.retention(), [Some(1.), Some(0.75), Some(0.75), None, None]);
        assert_eq!(survival.share_after(1300), Some(0.375));
        assert_eq!(survival.median(), Some(1200));
    }

    #[test]
    fn nothing_is_known_without_listenings() {
        assert_eq!(figures(&[], 0, HOUR), Figures::default());
        assert_eq!(Survival::of(&[]).retention(), [None; 5]);
    }
}
