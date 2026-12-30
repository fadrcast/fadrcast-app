// SPDX-License-Identifier: AGPL-3.0-only
//! Audio engine abstraction. Liquidsoap + Icecast first; replaceable later by a pure Rust engine.

mod control;
pub mod files;
pub mod gate;
mod http;
pub mod icecast;
mod liquidsoap;
pub mod live;
pub mod program;
pub mod script;
pub mod standby;

use async_trait::async_trait;
use fadrcast_core::Result;
use serde::Serialize;
use std::path::PathBuf;
use tokio::sync::{broadcast, watch};

pub use gate::{Doorman, Gate};
pub use icecast::{IcecastClient, IcecastConfig, ListenerCheck};
pub use liquidsoap::{LiquidsoapConfig, LiquidsoapEngine};
pub use live::LiveDoor;
pub use program::{Bed, Item, Kind, LONGEST_WAIT, Mix, Program};
pub use standby::Shelter;

/// Anything able to play a playlist continuously to a stream.
/// Seconds the engine needs to prepare a cut on time, on top of those where the next track may play over the
/// one on air.
pub const LEAD: i64 = 2;

#[async_trait]
pub trait Engine: Send + Sync {
    /// Start streaming and wait until the stream is reachable. Does nothing when already running.
    async fn start(&self, stream: Stream) -> Result<()>;
    /// Stop streaming. Does nothing when already stopped.
    async fn stop(&self) -> Result<()>;
    /// Go to the next track.
    async fn skip(&self) -> Result<()>;
    /// Go to the next track at this Unix time, for whoever listens. Ask for it early enough: see [`LEAD`].
    fn cut(&self, at: i64);
    /// The program changed: choose again the track prepared in advance.
    fn refresh(&self);
    /// Current status, and every change after it.
    fn status(&self) -> watch::Receiver<EngineStatus>;
    /// What the engine reports while it plays.
    fn events(&self) -> broadcast::Receiver<EngineEvent>;
}

/// What a station broadcasts. It applies from one start to the next.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Stream {
    /// Icecast mount point, such as `/stream/rock`.
    pub mount: String,
    pub name: String,
    /// Told to listeners and directories when it is not empty.
    pub genre: String,
    /// Told to listeners and directories when it is not empty.
    pub website: String,
    /// HTTP headers that Icecast passes on to listeners, such as those a directory reads.
    pub headers: Vec<(String, String)>,
    /// Mount point DJs type in their streaming software. Without it, nobody can take the air.
    pub live_mount: Option<String>,
    /// Files played while the program does not answer or has nothing to play.
    pub backup: Vec<PathBuf>,
}

#[cfg_attr(feature = "typescript", derive(ts_rs::TS), ts(export_to = "api.ts"))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum EngineState {
    #[default]
    Stopped,
    Starting,
    Running,
    /// The stream is down. The engine keeps trying to bring it back until it is stopped.
    Error,
}

#[cfg_attr(feature = "typescript", derive(ts_rs::TS), ts(export_to = "api.ts"))]
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize)]
pub struct EngineStatus {
    pub state: EngineState,
    /// Why the stream is down, when it is.
    pub message: Option<String>,
    /// The stream is up, but nobody has heard anything on it for a while.
    pub silent: bool,
    /// Times the audio process was relaunched since the last start.
    pub restarts: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EngineEvent {
    /// Something new is on air.
    Track(TrackStarted),
    /// Someone connected to take the air live.
    LiveStarted,
    LiveStopped,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct TrackStarted {
    /// Those of the [`Item`]; empty for a live or a file played for want of anything else.
    pub track_id: Option<i64>,
    pub origin: String,
    pub kind: Kind,
    pub title: String,
    pub artist: Option<String>,
    pub path: String,
}
