//! Domain types shared by every Fadrcast crate.

use serde::{Deserialize, Serialize};

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("invalid configuration: {0}")]
    Config(String),
    #[error("engine error: {0}")]
    Engine(String),
    #[error("another operation is in progress")]
    Busy,
    #[error("storage error: {0}")]
    Storage(String),
}

/// A station (one radio stream).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Station {
    pub id: i64,
    pub name: String,
    /// Icecast mount point, e.g. `/live`.
    pub mount: String,
}

/// Raw listener event, collected from the start even if not displayed yet.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ListenerEvent {
    pub station_id: i64,
    pub kind: ListenerEventKind,
    /// Unix timestamp (seconds).
    pub at: i64,
    /// Salted hash of the IP; the raw IP is never stored (GDPR).
    pub ip_hash: String,
    pub track: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ListenerEventKind {
    Connect,
    Disconnect,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn event_kind_serializes_snake_case() {
        let s = serde_json::to_string(&ListenerEventKind::Connect).unwrap();
        assert_eq!(s, "\"connect\"");
    }
}
