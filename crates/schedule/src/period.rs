// SPDX-License-Identifier: AGPL-3.0-only
//! When an ad may go on air.

use crate::{DAY, minutes_between};
use jiff::ToSpan;
use jiff::civil::{Date, DateTime};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

/// Dates, days of the week and hours, in the local time of the station. What is left empty limits nothing.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS), ts(export_to = "api.ts"))]
pub struct Period {
    /// First and last days, both included.
    #[cfg_attr(feature = "typescript", ts(type = "string | null"))]
    pub starts_on: Option<Date>,
    #[cfg_attr(feature = "typescript", ts(type = "string | null"))]
    pub ends_on: Option<Date>,
    /// From 0 (Monday) to 6 (Sunday).
    pub days: Vec<u8>,
    pub hours: Vec<Hours>,
}

/// Hours of a day. They may go past midnight: they still belong to the day they start on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS), ts(export_to = "api.ts"))]
pub struct Hours {
    /// Minutes since midnight.
    pub starts_at: u32,
    /// Minutes since midnight. At or before the start: the next day.
    pub ends_at: u32,
}

impl Period {
    /// Each day once, and dates and hours that exist.
    pub fn is_valid(&self) -> bool {
        let distinct: HashSet<_> = self.days.iter().filter(|day| **day < 7).collect();
        let in_order = self.starts_on.zip(self.ends_on).is_none_or(|(start, end)| start <= end);
        let hours = self.hours.iter().all(|hours| hours.starts_at < DAY && hours.ends_at <= DAY);
        in_order && hours && distinct.len() == self.days.len()
    }

    pub fn covers(&self, at: DateTime) -> bool {
        let minute = at.hour() as u32 * 60 + at.minute() as u32;
        if self.hours.is_empty() {
            return self.includes(at.date());
        }
        self.hours.iter().any(|hours| {
            let lasts = minutes_between(hours.starts_at, hours.ends_at);
            let since = |minute: u32| minute.checked_sub(hours.starts_at).is_some_and(|since| since < lasts);
            // It may have started the day before.
            since(minute) && self.includes(at.date())
                || since(minute + DAY) && at.date().checked_sub(1.day()).is_ok_and(|eve| self.includes(eve))
        })
    }

    fn includes(&self, date: Date) -> bool {
        self.starts_on.is_none_or(|start| start <= date)
            && self.ends_on.is_none_or(|end| date <= end)
            && (self.days.is_empty() || self.days.contains(&(date.weekday().to_monday_zero_offset() as u8)))
    }
}

/// Whether something limited to these periods may start at this time. Without a period, always.
pub fn is_open(periods: &[Period], at: DateTime) -> bool {
    periods.is_empty() || periods.iter().any(|period| period.covers(at))
}

#[cfg(test)]
mod tests {
    use super::*;
    use jiff::civil::date;

    const WEEKDAYS: [u8; 5] = [0, 1, 2, 3, 4];

    fn hours(starts_at: u32, ends_at: u32) -> Hours {
        Hours { starts_at: starts_at * 60, ends_at: ends_at * 60 }
    }

    #[test]
    fn dates_are_included() {
        let january =
            Period { starts_on: Some(date(2027, 1, 5)), ends_on: Some(date(2027, 1, 31)), ..Period::default() };
        let covers = |day, hour| january.covers(date(2027, 1, day).at(hour, 0, 0, 0));
        assert!(!covers(4, 23) && covers(5, 0) && covers(31, 23));
        assert!(!january.covers(date(2027, 2, 1).at(0, 0, 0, 0)), "it ended yesterday");
    }

    #[test]
    fn days_and_hours_add_up() {
        // Tuesday 5 January 2027.
        let peak = Period { days: WEEKDAYS.into(), hours: vec![hours(7, 9), hours(17, 19)], ..Period::default() };
        let covers = |day, hour, minute| peak.covers(date(2027, 1, day).at(hour, minute, 0, 0));
        assert!(covers(5, 7, 0) && covers(5, 8, 59) && covers(5, 18, 0));
        assert!(!covers(5, 9, 0) && !covers(5, 10, 0));
        assert!(!covers(9, 8, 0), "Saturday");
    }

    #[test]
    fn hours_past_midnight_belong_to_the_day_they_start_on() {
        let friday = date(2027, 1, 8);
        let night = Period { ends_on: Some(friday), days: vec![4], hours: vec![hours(22, 2)], ..Period::default() };
        assert!(night.covers(friday.at(22, 0, 0, 0)));
        assert!(night.covers(date(2027, 1, 9).at(1, 59, 0, 0)), "still the night of the last day");
        assert!(!night.covers(friday.at(1, 0, 0, 0)), "the night of Thursday");
        assert!(!night.covers(date(2027, 1, 9).at(2, 0, 0, 0)));
    }

    #[test]
    fn one_period_is_enough_and_none_means_always() {
        let at = date(2027, 1, 5).at(12, 0, 0, 0);
        let past = Period { ends_on: Some(date(2027, 1, 4)), ..Period::default() };
        assert!(is_open(&[], at));
        assert!(!is_open(std::slice::from_ref(&past), at));
        assert!(is_open(&[past, Period::default()], at));
    }

    #[test]
    fn nonsense_is_refused() {
        assert!(Period::default().is_valid());
        let backwards =
            Period { starts_on: Some(date(2027, 1, 5)), ends_on: Some(date(2027, 1, 4)), ..Period::default() };
        assert!(!backwards.is_valid());
        assert!(!Period { days: vec![1, 1], ..Period::default() }.is_valid());
        assert!(!Period { hours: vec![hours(24, 2)], ..Period::default() }.is_valid());
    }
}
