// SPDX-License-Identifier: AGPL-3.0-only
//! Replaces the running version of Fadrcast by another one, with Docker Compose.
//!
//! This runs in a container of its own, the only one that may talk to Docker: whoever does is master of the machine.
//! The server never talks to it directly. It leaves an [`Order`] in its own folder, and reads the [`Report`] that this
//! program writes in a folder the server cannot change. An order only names a version: the image is the one of the
//! Compose file, and the version has to be newer. Taking over the server therefore gives nothing more on the machine.

mod compose;
mod env;
mod run;
mod version;

pub use run::{Settings, main};
pub use version::Version;

use serde::{Deserialize, Serialize, de::DeserializeOwned};
use std::io;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

/// Written by the server, in the folder of its data.
pub const ORDER: &str = "updates/order.json";
/// Written by the updater, in its own folder.
pub const REPORT: &str = "report.json";
pub const ALIVE: &str = "alive.json";
/// Without news for this long, the updater does not run. It gives some every ten seconds.
pub const SILENCE: i64 = 45;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Order {
    pub id: i64,
    pub from: Version,
    pub to: Version,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS), ts(export_to = "api.ts"))]
pub enum Stage {
    /// Nothing changes for the station until this and the next one are over.
    Downloading,
    Saving,
    Restarting,
    /// The new version answers: is the stream back?
    Checking,
    /// It is not: the previous version and its database come back.
    Restoring,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS), ts(export_to = "api.ts"))]
pub enum Outcome {
    Done,
    /// Nothing was touched.
    Failed,
    /// The previous version is back.
    RolledBack,
    /// Neither version starts: someone has to go and see.
    Broken,
}

impl Outcome {
    pub fn name(self) -> &'static str {
        match self {
            Self::Done => "done",
            Self::Failed => "failed",
            Self::RolledBack => "rolled_back",
            Self::Broken => "broken",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS), ts(export_to = "api.ts", rename = "UpdateReason"))]
pub enum Reason {
    /// The server has this version, or a newer one.
    NotNewer,
    NoRoom,
    Download,
    /// The database could not be copied.
    Backup,
    Settings,
    /// The new version does not start.
    Start,
    /// It does, but the station is not heard.
    Silent,
    /// The machine or the updater stopped in the middle.
    Interrupted,
    /// Nobody took the order.
    NoUpdater,
}

impl Reason {
    pub fn name(self) -> &'static str {
        match self {
            Self::NotNewer => "not_newer",
            Self::NoRoom => "no_room",
            Self::Download => "download",
            Self::Backup => "backup",
            Self::Settings => "settings",
            Self::Start => "start",
            Self::Silent => "silent",
            Self::Interrupted => "interrupted",
            Self::NoUpdater => "no_updater",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Report {
    pub id: i64,
    pub from: Version,
    pub to: Version,
    pub stage: Stage,
    pub started_at: i64,
    pub finished_at: Option<i64>,
    pub outcome: Option<Outcome>,
    pub reason: Option<Reason>,
    /// What the programs said, for whoever looks into it.
    pub detail: Option<String>,
    /// What it takes to go back, known before anything changes.
    pub way_back: Option<WayBack>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WayBack {
    /// What the settings said about the version, if they did.
    pub version: Option<String>,
    /// Copy of the database.
    pub copy: String,
    /// The stations that should be heard were.
    pub heard: bool,
    /// Fingerprint of the configuration of Icecast.
    pub icecast: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Alive {
    pub at: i64,
    /// Why it cannot update this installation.
    pub problem: Option<String>,
}

pub fn now() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |time| time.as_secs().cast_signed())
}

/// Written whole, or not at all: the other side reads it at any time.
pub fn write(path: &Path, value: &impl Serialize) -> io::Result<()> {
    let partial = path.with_extension("partial");
    std::fs::write(&partial, serde_json::to_vec_pretty(value)?)?;
    std::fs::rename(partial, path)
}

/// `None` when there is nothing there, or nothing that makes sense.
pub fn read<T: DeserializeOwned>(path: &Path) -> Option<T> {
    // Not a pipe, which would never end.
    let is_small = std::fs::metadata(path).is_ok_and(|file| file.is_file() && file.len() < 100_000);
    is_small.then(|| std::fs::read(path).ok()).flatten().and_then(|content| serde_json::from_slice(&content).ok())
}
