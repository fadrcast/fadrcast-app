// SPDX-License-Identifier: AGPL-3.0-only
//! Compares the listening sessions known so far with the listeners Icecast reports.

/// A session that is still open in the database.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpenSession {
    pub id: i64,
    /// Identifier given by Icecast. It starts again from zero when Icecast restarts.
    pub client: u64,
    /// Unix timestamps, in seconds.
    pub connected_at: i64,
}

/// Icecast rounds the durations it reports to the second, and takes some time to answer.
const TOLERANCE: i64 = 5;

impl OpenSession {
    pub fn is(&self, client: u64, connected_at: i64) -> bool {
        self.client == client && (self.connected_at - connected_at).abs() <= TOLERANCE
    }
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Differences {
    /// Positions, in the list of Icecast, of the listeners without a session yet.
    pub arrived: Vec<usize>,
    /// Sessions whose listener is gone.
    pub gone: Vec<i64>,
}

/// `connected` holds the Icecast identifier and the connection time of each listener.
pub fn compare(open: &[OpenSession], connected: &[(u64, i64)]) -> Differences {
    let matches = |session: &OpenSession, listener: &(u64, i64)| session.is(listener.0, listener.1);
    Differences {
        arrived: (0..connected.len())
            .filter(|index| !open.iter().any(|session| matches(session, &connected[*index])))
            .collect(),
        gone: open
            .iter()
            .filter(|session| !connected.iter().any(|listener| matches(session, listener)))
            .map(|session| session.id)
            .collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn open(id: i64, client: u64, connected_at: i64) -> OpenSession {
        OpenSession { id, client, connected_at }
    }

    #[test]
    fn finds_who_came_and_who_left() {
        let sessions = [open(1, 10, 1000), open(2, 11, 1000)];
        let differences = compare(&sessions, &[(11, 1001), (12, 1500)]);
        assert_eq!(differences, Differences { arrived: vec![1], gone: vec![1] });
    }

    #[test]
    fn an_identifier_reused_after_a_restart_of_icecast_is_someone_else() {
        let differences = compare(&[open(1, 3, 1000)], &[(3, 9000)]);
        assert_eq!(differences, Differences { arrived: vec![0], gone: vec![1] });
    }
}
