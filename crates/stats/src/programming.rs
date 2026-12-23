// SPDX-License-Identifier: AGPL-3.0-only
//! What the audience does during each track, compared to what it usually does.
//!
//! People leave all the time, more at some hours than others and mostly at the beginning of a listening. The
//! departures during a track are therefore compared to those expected from the same listeners, listening for as
//! long, at the same kind of hour, during the other tracks. The difference is an association, not a cause.

use crate::listens::{Ending, Listen};
use std::collections::HashMap;

/// What a player holds in advance: people react to what went on air this many seconds before.
const BUFFER: i64 = 8;
/// People who just arrived leave much more often than the others: they are counted apart.
const AGES: [i64; 2] = [5 * 60, 30 * 60];
/// Below these, chance alone explains anything.
const MIN_PLAYS: usize = 5;
const MIN_EXPECTED: f64 = 10.;
/// How unlikely a difference must be, in standard deviations. At 3, a library of 400 tracks would show one by chance.
const SURPRISE: f64 = 4.;
/// Smaller differences may be real, but are not worth a word.
const NOTABLE: f64 = 0.15;

#[derive(Debug, Clone, Copy)]
pub struct Play {
    pub start: i64,
    pub end: i64,
    /// Identifies what is compared to the rest.
    pub track: i64,
    /// Kind of hour: only plays of the same kind are compared.
    pub moment: u16,
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Reaction {
    /// Listening time of everyone, in seconds.
    pub seconds: i64,
    pub departures: i64,
    /// Departures there would have been during another track.
    pub expected: f64,
}

#[derive(Debug, Clone, Copy, Default)]
struct Cell {
    seconds: i64,
    departures: i64,
}

impl Cell {
    fn add(&mut self, other: Cell) {
        self.seconds += other.seconds;
        self.departures += other.departures;
    }
}

/// One reaction for each play. Plays are sorted and do not overlap.
pub fn reactions(plays: &[Play], listens: &[Listen]) -> Vec<Reaction> {
    let mut cells = vec![[Cell::default(); AGES.len() + 1]; plays.len()];
    for listen in listens {
        let (start, end) = (listen.start - BUFFER, listen.end - BUFFER);
        let first = plays.partition_point(|play| play.end <= start);
        for (play, cells) in plays.iter().zip(&mut cells).skip(first) {
            if play.start >= end {
                break;
            }
            for (age, cell) in cells.iter_mut().enumerate() {
                let from = age.checked_sub(1).map_or(0, |before| AGES[before]);
                let to = AGES.get(age).copied().unwrap_or(i64::MAX - start.abs());
                let present = (start + to).min(end).min(play.end) - (start + from).max(start).max(play.start);
                cell.seconds += present.max(0);
                let leaves = listen.ending == Ending::Left && end <= play.end && (from..to).contains(&(end - start));
                cell.departures += i64::from(leaves);
            }
        }
    }

    let mut everyone: HashMap<(u16, usize), Cell> = HashMap::new();
    let mut own: HashMap<(i64, u16, usize), Cell> = HashMap::new();
    for (play, cells) in plays.iter().zip(&cells) {
        for (age, cell) in cells.iter().enumerate() {
            everyone.entry((play.moment, age)).or_default().add(*cell);
            own.entry((play.track, play.moment, age)).or_default().add(*cell);
        }
    }
    let expected = |play: &Play, age: usize, cell: &Cell| {
        let (all, own) = (everyone[&(play.moment, age)], own[&(play.track, play.moment, age)]);
        let others = all.seconds - own.seconds;
        // With nothing to compare to, a play is as expected.
        if others == 0 {
            return cell.departures as f64;
        }
        cell.seconds as f64 * (all.departures - own.departures) as f64 / others as f64
    };
    plays
        .iter()
        .zip(&cells)
        .map(|(play, cells)| Reaction {
            seconds: cells.iter().map(|cell| cell.seconds).sum(),
            departures: cells.iter().map(|cell| cell.departures).sum(),
            expected: cells.iter().enumerate().map(|(age, cell)| expected(play, age, cell)).sum(),
        })
        .collect()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    NotEnoughData,
    Usual,
    /// People leave more than during the other tracks.
    Loses,
    /// People leave less than during the other tracks.
    Keeps,
}

/// What several plays of a same track say together.
pub fn verdict(plays: usize, departures: i64, expected: f64) -> Verdict {
    if plays < MIN_PLAYS || expected < MIN_EXPECTED {
        return Verdict::NotEnoughData;
    }
    // Square roots make the spread of a count independent of its size (Anscombe).
    let surprise = 2. * ((departures as f64 + 0.375).sqrt() - (expected + 0.375).sqrt());
    let difference = departures as f64 / expected - 1.;
    if surprise.abs() < SURPRISE || difference.abs() < NOTABLE {
        Verdict::Usual
    } else if difference > 0. {
        Verdict::Loses
    } else {
        Verdict::Keeps
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use fastrand::Rng;

    const LENGTH: i64 = 180;
    const TRACKS: i64 = 40;
    const DAY: i64 = 86_400;

    /// Sixty days of radio. People leave ten times more at midnight than at noon, and twice more in the first
    /// minutes. During `repulsive`, they leave three times more.
    fn simulate(repulsive: Option<i64>, seed: u64) -> (Vec<Play>, Vec<Listen>) {
        let mut rng = Rng::with_seed(seed);
        let plays: Vec<_> = (0..60 * DAY / LENGTH)
            .map(|index| {
                let start = index * LENGTH;
                let moment = (start % DAY / (3 * 3600)) as u16;
                Play { start, end: start + LENGTH, track: rng.i64(0..TRACKS), moment }
            })
            .collect();
        let mut listens = Vec::new();
        for listener in 0..6000 {
            let start = rng.i64(0..59 * DAY);
            let mut now = start;
            let ending = loop {
                let play = &plays[((now - BUFFER).max(0) / LENGTH) as usize];
                let mut leaving = if play.moment == 0 { 0.02 } else { 0.002 };
                if now - start < 300 {
                    leaving *= 2.;
                }
                if Some(play.track) == repulsive {
                    leaving *= 3.;
                }
                now += 10;
                if rng.f64() < leaving {
                    break Ending::Left;
                }
                if now > start + DAY {
                    break Ending::Interrupted;
                }
            };
            listens.push(Listen { listener, country: None, start, end: now, ending });
        }
        (plays, listens)
    }

    fn verdicts(plays: &[Play], listens: &[Listen]) -> Vec<Verdict> {
        let reactions = reactions(plays, listens);
        (0..TRACKS)
            .map(|track| {
                let own: Vec<_> =
                    plays.iter().zip(&reactions).filter(|(play, _)| play.track == track).map(|(_, own)| own).collect();
                let departures = own.iter().map(|reaction| reaction.departures).sum();
                verdict(own.len(), departures, own.iter().map(|reaction| reaction.expected).sum())
            })
            .collect()
    }

    #[test]
    fn a_track_people_run_away_from_stands_out_alone() {
        for seed in 0..5 {
            let (plays, listens) = simulate(Some(7), seed);
            let verdicts = verdicts(&plays, &listens);
            let notable: Vec<_> = (0..TRACKS).zip(verdicts).filter(|(_, verdict)| *verdict != Verdict::Usual).collect();
            assert_eq!(notable, [(7, Verdict::Loses)], "seed {seed}");
        }
    }

    #[test]
    fn nothing_stands_out_when_every_track_is_the_same() {
        for seed in 10..15 {
            let (plays, listens) = simulate(None, seed);
            assert!(verdicts(&plays, &listens).iter().all(|verdict| *verdict == Verdict::Usual), "seed {seed}");
        }
    }

    #[test]
    fn every_second_and_every_departure_go_to_what_was_heard() {
        let plays = [(0, 100, 1), (100, 200, 2), (300, 400, 3)].map(|(start, end, track)| Play {
            start,
            end,
            track,
            moment: 0,
        });
        let listen = |start, end, ending| Listen { listener: 1, country: None, start, end, ending };
        let reactions = reactions(
            &plays,
            &[
                // Leaves 3 seconds after the second track went on air: still hears the first one.
                listen(58, 103, Ending::Left),
                // Goes through a silence.
                listen(158, 358, Ending::Left),
                listen(308, 408, Ending::Ongoing),
            ],
        );
        let found: Vec<_> = reactions.iter().map(|reaction| (reaction.seconds, reaction.departures)).collect();
        assert_eq!(found, [(45, 1), (50, 0), (150, 1)]);
    }

    #[test]
    fn a_few_plays_prove_nothing() {
        assert_eq!(verdict(4, 100, 20.), Verdict::NotEnoughData);
        assert_eq!(verdict(50, 9, 3.), Verdict::NotEnoughData);
        assert_eq!(verdict(50, 26, 20.), Verdict::Usual);
        assert_eq!(verdict(50, 45, 20.), Verdict::Loses);
        assert_eq!(verdict(50, 5, 20.), Verdict::Keeps);
    }
}
