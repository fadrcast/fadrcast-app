//! Audio engine abstraction. Liquidsoap + Icecast first; replaceable later by a pure Rust engine.

pub mod files;
pub mod icecast;
mod liquidsoap;
pub mod script;

use async_trait::async_trait;
use fadrcast_core::Result;
use serde::{Deserialize, Serialize};
use tokio::sync::{broadcast, watch};

pub use icecast::{IcecastClient, IcecastConfig};
pub use liquidsoap::{LiquidsoapConfig, LiquidsoapEngine};

/// Anything able to play a playlist continuously to a stream.
#[async_trait]
pub trait Engine: Send + Sync {
    /// Start streaming and wait until the stream is reachable. Does nothing when already running.
    async fn start(&self) -> Result<()>;
    /// Stop streaming. Does nothing when already stopped.
    async fn stop(&self) -> Result<()>;
    /// Current status, and every change after it.
    fn status(&self) -> watch::Receiver<EngineStatus>;
    /// What the engine reports while it plays.
    fn events(&self) -> broadcast::Receiver<EngineEvent>;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EngineState {
    #[default]
    Stopped,
    Starting,
    Running,
    /// The stream is down. The engine keeps trying to bring it back until it is stopped.
    Error,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct EngineStatus {
    pub state: EngineState,
    /// Why the stream is down, when it is.
    pub message: Option<String>,
    /// Times the audio process was relaunched since the last start.
    pub restarts: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EngineEvent {
    /// A new track went on air.
    Track(TrackStarted),
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Deserialize)]
#[serde(default)]
pub struct TrackStarted {
    pub title: String,
    pub artist: String,
    pub path: String,
}
