// SPDX-License-Identifier: AGPL-3.0-only
//! The hour of the night when the fewest people listen.

use crate::models::Station;
use laravel::db;

const HOUR: i64 = 3600;
/// The night ends here, in the time zone of the first station.
pub const MORNING: i64 = 6;
/// Weeks, so that each day counts as much.
const MEMORY: i64 = 28 * 86_400;
/// The quietest one, for want of anything better.
const USUAL: i64 = 4;

/// Seconds listened to at each hour of the day, over the last weeks, whatever the station.
pub async fn load(station: &Station, now: i64) -> laravel::Result<[i64; 24]> {
    let since = now - MEMORY;
    let listenings = db::query!(
        "SELECT MAX(connected_at, {since}), MIN(COALESCE(disconnected_at, last_seen_at), {now}) FROM listener_sessions
         WHERE NOT is_bot AND COALESCE(disconnected_at, last_seen_at) > {since}"
    )
    .select_as::<(i64, i64)>()
    .await?;
    Ok(hours(&listenings, |at| hour(station, at)))
}

fn hours(listenings: &[(i64, i64)], hour: impl Fn(i64) -> i64) -> [i64; 24] {
    // By hour of the clock first: the time zone is slow to ask for each listening.
    let mut clock = std::collections::HashMap::<i64, i64>::new();
    for &(start, end) in listenings {
        let mut at = start;
        while at < end {
            let next = (at.div_euclid(HOUR) + 1) * HOUR;
            *clock.entry(at.div_euclid(HOUR)).or_default() += next.min(end) - at;
            at = next;
        }
    }
    let mut load = [0; 24];
    for (each, seconds) in clock {
        load[hour(each * HOUR).rem_euclid(24) as usize] += seconds;
    }
    load
}

fn hour(station: &Station, at: i64) -> i64 {
    station.local(at).hour().into()
}

/// Start of the quietest hour of the night, among those of the day that follows `from`.
pub fn quietest(station: &Station, load: &[i64; 24], from: i64) -> i64 {
    let minutes = i64::from(station.local(from).minute()) * 60 + from.rem_euclid(60);
    let first = if minutes == 0 { from } else { from - minutes + HOUR };
    let night = (0..24).map(|hours| first + hours * HOUR).filter(|at| hour(station, *at) < MORNING);
    night
        .min_by_key(|at| {
            let hour = hour(station, *at);
            (load[hour as usize], (hour - USUAL).abs(), *at)
        })
        .unwrap_or(first)
}

/// When the night of this hour is over.
pub fn end(station: &Station, at: i64) -> i64 {
    at + (MORNING - hour(station, at)).max(1) * HOUR
}

#[cfg(test)]
mod tests {
    use super::*;
    use laravel::Application;

    /// Monday 2 March 2026 at midnight in Paris.
    const MONDAY: i64 = 1_772_406_000;

    #[test]
    fn a_long_listening_counts_in_each_of_its_hours() {
        let load = hours(&[(1800, 3 * HOUR), (HOUR, HOUR + 60)], |at| at / HOUR);
        assert_eq!(load[..4], [1800, 3660, 3600, 0]);
    }

    #[laravel::test(app = crate::testing::create)]
    async fn the_fewest_people_and_never_during_the_day(_app: Application) -> laravel::Result<()> {
        let mut station = crate::testing::station().await?;
        station.timezone = "Europe/Paris".into();
        // Nobody ever: at four.
        let noon = MONDAY + 12 * HOUR + 1234;
        assert_eq!(quietest(&station, &[0; 24], noon), MONDAY + 28 * HOUR);
        let mut load = [0; 24];
        load[..6].copy_from_slice(&[9, 5, 2, 4, 8, 7]);
        assert_eq!(quietest(&station, &load, noon), MONDAY + 26 * HOUR);
        // Too late for two o'clock this night: the next one.
        assert_eq!(quietest(&station, &load, MONDAY + 2 * HOUR + 1), MONDAY + 26 * HOUR);
        assert_eq!(quietest(&station, &load, MONDAY + 2 * HOUR), MONDAY + 2 * HOUR);
        assert_eq!(end(&station, MONDAY + 2 * HOUR), MONDAY + 6 * HOUR);
        // Half an hour apart from everyone.
        station.timezone = "Asia/Kolkata".into();
        let at = quietest(&station, &load, noon);
        assert_eq!((station.local(at).hour(), station.local(at).minute()), (2, 0));
        Ok(())
    }
}
