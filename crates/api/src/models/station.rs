// SPDX-License-Identifier: AGPL-3.0-only
use crate::models::{Dj, Playlist, Slot, Track};
use fadrcast_schedule::JingleRule;
use laravel::model::{HasMany, model};
use laravel::prelude::*;
use laravel::time::Timestamp;
use laravel::time::civil::{Date, DateTime};
use serde::{Deserialize, Serialize};

/// A radio station: one stream.
#[model]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "api.ts"))]
pub struct Station {
    pub id: i64,
    pub team_id: i64,
    pub name: String,
    /// Icecast mount point, such as `/live`.
    pub mount: String,
    /// IANA name of its time zone, such as `Europe/Paris`.
    #[default]
    pub timezone: String,
    /// What plays outside of the schedule. Without it, the whole library.
    pub playlist_id: Option<i64>,
    /// Seconds of mix between two tracks.
    #[default]
    pub crossfade: f64,
    /// Play every track at the same loudness.
    #[default]
    pub normalize: bool,
    /// Without it, no jingle.
    pub jingle_playlist_id: Option<i64>,
    #[default]
    pub jingle_every: i64,
    #[default]
    pub jingle_unit: JingleUnit,
    /// Name of the image shown for tracks without one.
    pub cover: Option<String>,
    /// Its music, relative to the music folder of the server. Empty: that folder itself.
    #[default]
    #[serde(skip)]
    pub folder: String,
    /// Someone put it on air and nobody stopped it since: it goes back there when the server restarts.
    #[default]
    #[serde(skip)]
    pub on_air: bool,
    /// Older listenings are deleted, or about to be: only their figures remain.
    #[serde(skip)]
    pub audience_since: Option<i64>,
    #[cfg_attr(test, ts(type = "string | null"))]
    pub created_at: Option<Timestamp>,
    #[cfg_attr(test, ts(type = "string | null"))]
    pub updated_at: Option<Timestamp>,

    // What a route may name after the station: anything of another one is not found.
    #[has_many]
    #[cfg_attr(test, ts(skip))]
    pub playlists: HasMany<Playlist>,
    #[has_many]
    #[cfg_attr(test, ts(skip))]
    pub tracks: HasMany<Track>,
    #[has_many]
    #[cfg_attr(test, ts(skip))]
    pub slots: HasMany<Slot>,
    #[has_many]
    #[cfg_attr(test, ts(skip))]
    pub djs: HasMany<Dj>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "api.ts"))]
pub enum JingleUnit {
    Tracks,
    Minutes,
}

impl Station {
    pub fn jingle_rule(&self) -> JingleRule {
        match (self.jingle_playlist_id, self.jingle_unit) {
            (None, _) => JingleRule::Never,
            (Some(_), JingleUnit::Tracks) => JingleRule::EveryTracks(self.jingle_every),
            (Some(_), JingleUnit::Minutes) => JingleRule::EveryMinutes(self.jingle_every),
        }
    }

    pub fn today(&self) -> Date {
        self.local(crate::audience::now()).date()
    }

    /// This Unix time, for whoever lives in the time zone of the station.
    pub fn local(&self, at: i64) -> DateTime {
        let at = Timestamp::from_second(at).unwrap_or_default();
        // The name was checked when it was saved, unless it comes from the environment.
        at.in_tz(&self.timezone).or_else(|_| at.in_tz("UTC")).expect("UTC always exists").datetime()
    }

    /// Minute of the week at this Unix time, in the time zone of the station.
    pub fn local_minute(&self, at: i64) -> u32 {
        let local = self.local(at);
        let day = local.weekday().to_monday_zero_offset();
        fadrcast_schedule::minute_of_week(day as u8, local.hour() as u32, local.minute() as u32)
    }
}

#[cfg(test)]
mod tests {
    use laravel::Application;

    #[laravel::test(app = crate::testing::create)]
    async fn the_schedule_follows_daylight_saving_time(_app: Application) -> laravel::Result<()> {
        let mut station = crate::testing::station().await?;
        station.timezone = "Europe/Paris".into();
        // Monday 2026-03-23 and Monday 2026-03-30, both at 08:00 UTC, before and after the change of hour.
        assert_eq!(station.local_minute(1_774_252_800), 9 * 60);
        assert_eq!(station.local_minute(1_774_252_800 + 7 * 86_400), 10 * 60);
        Ok(())
    }
}
