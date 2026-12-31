// SPDX-License-Identifier: AGPL-3.0-only
//! From connections to listenings: what a person did, whatever their player and network did.

/// A player that comes back within this time never left: the network failed, or the person paused.
const RECONNECTION: i64 = 120;
/// Below this, nobody listened: a player testing the address, or a click by mistake.
const SHORTEST: i64 = 10;
/// How far from the end of the stream a disconnection is still its consequence.
const CUT_BEFORE: i64 = 5;
/// Without a stream, listeners are only looked for every 15 seconds.
const CUT_AFTER: i64 = 20;

/// A connection to the stream, as Icecast sees it.
#[derive(Debug, Clone)]
pub struct Connection {
    /// Who listens: the same number for the same person. A text for each connection would weigh too much.
    pub listener: u32,
    pub country: Option<String>,
    pub start: i64,
    /// Nothing while it lasts.
    pub end: Option<i64>,
    /// Nobody saw it end.
    pub end_estimated: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ending {
    /// The person stopped listening.
    Left,
    /// The stream or the server stopped, or nobody was watching: the person might have stayed.
    Interrupted,
    Ongoing,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Listen {
    /// The same number for the same person.
    pub listener: u32,
    pub country: Option<String>,
    pub start: i64,
    /// For now, if it is ongoing.
    pub end: i64,
    pub ending: Ending,
}

impl Listen {
    pub fn duration(&self) -> i64 {
        self.end - self.start
    }

    /// Seconds spent in this period.
    pub fn within(&self, from: i64, to: i64) -> i64 {
        (self.end.min(to) - self.start.max(from)).max(0)
    }
}

/// Put together the connections of a same listening. `cuts` holds the moments the stream went off air, sorted.
pub fn listens(mut connections: Vec<Connection>, cuts: &[i64], now: i64) -> Vec<Listen> {
    connections.sort_by_key(|connection| (connection.listener, connection.start));
    let mut listens: Vec<Listen> = Vec::new();
    let mut listener = 0;
    let mut name = None;
    // Those of this person that a connection may still go on. A player can come back thousands of times.
    let mut open: Vec<usize> = Vec::new();
    for connection in connections {
        if name != Some(connection.listener) {
            listener += 1;
            name = Some(connection.listener);
            open.clear();
        }
        let end = connection.end.unwrap_or(now).max(connection.start);
        let ending = match connection.end {
            None => Ending::Ongoing,
            Some(end) if connection.end_estimated || is_cut(cuts, end) => Ending::Interrupted,
            Some(_) => Ending::Left,
        };
        // Two connections that overlap for long are two players: two people behind the same address, perhaps.
        // Connections come by start: what ended too long before this one is over for those that follow as well.
        open.retain(|&index| connection.start - listens[index].end <= RECONNECTION);
        let before = open
            .iter()
            .copied()
            .filter(|&index| listens[index].ending != Ending::Ongoing)
            .filter(|&index| (connection.start - listens[index].end).abs() <= RECONNECTION)
            .max_by_key(|&index| listens[index].end);
        match before.map(|index| &mut listens[index]) {
            Some(listen) if end >= listen.end => (listen.end, listen.ending) = (end, ending),
            Some(_) => {}
            None => {
                open.push(listens.len());
                listens.push(Listen { listener, country: connection.country, start: connection.start, end, ending })
            }
        }
    }
    listens.retain(|listen| listen.duration() >= SHORTEST);
    listens
}

fn is_cut(cuts: &[i64], end: i64) -> bool {
    let next = cuts.partition_point(|cut| *cut < end - CUT_AFTER);
    cuts.get(next).is_some_and(|cut| *cut <= end + CUT_BEFORE)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn connection(listener: &str, start: i64, end: impl Into<Option<i64>>) -> Connection {
        let listener = u32::from(listener.as_bytes()[0]);
        Connection { listener, country: None, start, end: end.into(), end_estimated: false }
    }

    fn summary(listens: &[Listen]) -> Vec<(u32, i64, i64, Ending)> {
        listens.iter().map(|listen| (listen.listener, listen.start, listen.end, listen.ending)).collect()
    }

    #[test]
    fn a_short_absence_is_not_a_departure() {
        let connections = vec![
            connection("a", 1000, 1600),
            connection("a", 1700, 2000),
            connection("a", 2121, 3000),
            connection("b", 1650, None),
        ];
        assert_eq!(
            summary(&listens(connections, &[], 5000)),
            [(1, 1000, 2000, Ending::Left), (1, 2121, 3000, Ending::Left), (2, 1650, 5000, Ending::Ongoing),]
        );
    }

    #[test]
    fn a_player_that_tests_the_address_first_listens_once() {
        let connections = vec![connection("a", 1000, 1001), connection("a", 1000, 4000), connection("b", 1000, 1009)];
        assert_eq!(summary(&listens(connections, &[], 5000)), [(1, 1000, 4000, Ending::Left)]);
    }

    #[test]
    fn two_players_at_once_are_two_listenings_of_one_listener() {
        let connections = vec![connection("a", 1000, 4000), connection("a", 2000, 3000)];
        assert_eq!(listens(connections, &[], 5000).len(), 2);
    }

    #[test]
    fn a_player_that_comes_back_all_day_listens_once() {
        let connections = (0..1000).map(|turn| connection("a", turn * 100, turn * 100 + 60)).collect();
        assert_eq!(summary(&listens(connections, &[], 200_000)), [(1, 0, 99_960, Ending::Left)]);
    }

    #[test]
    fn a_stream_that_stops_makes_nobody_leave() {
        let mut lost = connection("d", 1000, 1500);
        lost.end_estimated = true;
        let connections =
            vec![connection("a", 1000, 2017), connection("b", 1000, 1997), connection("c", 1000, 2030), lost];
        let endings: Vec<_> = listens(connections, &[500, 2000], 5000).iter().map(|listen| listen.ending).collect();
        assert_eq!(endings, [Ending::Interrupted, Ending::Interrupted, Ending::Left, Ending::Interrupted]);
    }
}
