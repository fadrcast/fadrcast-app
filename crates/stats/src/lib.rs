//! Audience aggregates computed from raw listener events.

use fadrcast_core::{ListenerEvent, ListenerEventKind};
use std::collections::HashSet;

/// Number of distinct listeners (by hashed IP) that connected at least once.
pub fn unique_listeners(events: &[ListenerEvent]) -> usize {
    events
        .iter()
        .filter(|e| e.kind == ListenerEventKind::Connect)
        .map(|e| e.ip_hash.as_str())
        .collect::<HashSet<_>>()
        .len()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ev(kind: ListenerEventKind, ip: &str) -> ListenerEvent {
        ListenerEvent { station_id: 1, kind, at: 0, ip_hash: ip.into(), track: None }
    }

    #[test]
    fn counts_unique_connects() {
        let events = vec![
            ev(ListenerEventKind::Connect, "a"),
            ev(ListenerEventKind::Connect, "a"),
            ev(ListenerEventKind::Connect, "b"),
            ev(ListenerEventKind::Disconnect, "c"),
        ];
        assert_eq!(unique_listeners(&events), 2);
    }
}
