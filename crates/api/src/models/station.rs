// SPDX-License-Identifier: AGPL-3.0-only
use crate::models::{ApiKey, Clock, Directory, Dj, Interruption, Playlist, Podcast, RemoteFile, Slot, Track};
use fadrcast_engine::standby::station_mount;
use laravel::db;
use laravel::model::{HasMany, model};
use laravel::prelude::*;
use laravel::time::civil::{Date, DateTime};
use laravel::time::{Timestamp, ToSpan, ZonedDateTime};
use serde::{Deserialize, Serialize};

/// A radio station: one stream.
#[model]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "api.ts"))]
pub struct Station {
    pub id: i64,
    pub team_id: i64,
    pub name: String,
    /// Icecast mount point, such as `/stream/rock`.
    pub mount: String,
    /// IANA name of its time zone, such as `Europe/Paris`.
    #[default]
    pub timezone: String,
    /// What plays outside of the schedule. Without it, all the music of the library.
    pub clock_id: Option<i64>,
    /// Seconds of mix between two tracks.
    #[default]
    pub crossfade: f64,
    /// Play every track at the same loudness.
    #[default]
    pub normalize: bool,
    /// How far under the voices of its new interruptions a bed plays, in decibels.
    #[default]
    pub bed_below: i64,
    /// Minutes before music by the same artist may start again. 0: never twice in a row, and that is all.
    #[default]
    pub artist_gap: i64,
    /// Minutes before the same title may start again. 0: once most of the others have played.
    #[default]
    pub title_gap: i64,
    /// Name of the image shown for tracks without one.
    pub cover: Option<String>,
    /// Which countries may listen.
    #[default]
    #[serde(skip)]
    pub geo_mode: GeoMode,
    /// ISO 3166-1 codes that `geo_mode` is about.
    #[serde(skip)]
    pub geo_countries: Option<db::Json<Vec<String>>>,
    /// Its music, relative to the music folder of the server. Empty for an older station whose files could not be
    /// moved: that folder itself.
    #[default]
    #[serde(skip)]
    pub folder: String,
    /// Someone put it on air and nobody stopped it since: it goes back there when the server restarts.
    #[default]
    #[serde(skip)]
    pub on_air: bool,
    /// Where its clock is.
    #[serde(skip)]
    pub round: Option<db::Json<Round>>,
    /// What it says about itself to directories, and whether it does.
    #[serde(skip)]
    pub directory: Option<db::Json<Directory>>,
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
    pub api_keys: HasMany<ApiKey>,
    #[has_many]
    #[cfg_attr(test, ts(skip))]
    pub playlists: HasMany<Playlist>,
    #[has_many]
    #[cfg_attr(test, ts(skip))]
    pub clocks: HasMany<Clock>,
    #[has_many]
    #[cfg_attr(test, ts(skip))]
    pub tracks: HasMany<Track>,
    #[has_many]
    #[cfg_attr(test, ts(skip))]
    pub slots: HasMany<Slot>,
    #[has_many]
    #[cfg_attr(test, ts(skip))]
    pub interruptions: HasMany<Interruption>,
    #[has_many]
    #[cfg_attr(test, ts(skip))]
    pub djs: HasMany<Dj>,
    #[has_many]
    #[cfg_attr(test, ts(skip))]
    pub podcasts: HasMany<Podcast>,
    #[has_many]
    #[cfg_attr(test, ts(skip))]
    pub remote_files: HasMany<RemoteFile>,
}

/// One list of countries, read one way or the other: never both.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "api.ts"))]
pub enum GeoMode {
    #[default]
    Off,
    /// Everyone but these countries.
    Block,
    /// These countries only.
    Allow,
}

/// The clock on air, and the slot that plays it with the time it started, unless it is the usual one.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Programme {
    pub clock_id: i64,
    pub slot: Option<(i64, DateTime)>,
}

/// How far a clock is.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Round {
    pub programme: Programme,
    pub step: usize,
    /// Tracks of this step that went on air.
    pub played: i64,
}

impl Station {
    /// The station someone listens to at this mount point, even while they wait for it.
    pub async fn listened_at(mount: &str) -> laravel::Result<Option<Self>> {
        Self::query().filter(Self::mount.eq(station_mount(mount))).first().await
    }

    pub fn description(&self) -> Directory {
        self.directory.as_ref().map(|directory| directory.0.clone()).unwrap_or_default()
    }

    /// Whether someone in this country may listen. An unknown country is let in: a local network, or an address the
    /// database does not know.
    pub fn lets_in(&self, country: Option<&str>) -> bool {
        let Some(country) = country else { return true };
        let listed = self.geo_countries.as_ref().is_some_and(|countries| countries.0.iter().any(|c| c == country));
        match self.geo_mode {
            GeoMode::Off => true,
            GeoMode::Block => !listed,
            GeoMode::Allow => listed,
        }
    }

    /// What the schedule plays at this time. Nothing: any music of the library.
    pub async fn programme(&self, at: i64) -> laravel::Result<Option<Programme>> {
        let slot = Slot::at(self.id, self.local_minute(at)).await?;
        self.programme_of(slot.as_ref(), at)
    }

    /// The same, when this slot is the one on air at this time.
    pub fn programme_of(&self, slot: Option<&Slot>, at: i64) -> laravel::Result<Option<Programme>> {
        if let Some(slot) = slot {
            let since = slot.hours().since(self.local_minute(at)).unwrap_or(0);
            let now = self.local(at).with().second(0).build()?;
            let started = now.checked_sub(i64::from(since).minutes())?;
            return Ok(Some(Programme { clock_id: slot.clock_id, slot: Some((slot.id, started)) }));
        }
        Ok(self.clock_id.map(|clock_id| Programme { clock_id, slot: None }))
    }

    pub fn today(&self) -> Date {
        self.local(crate::audience::now()).date()
    }

    /// This Unix time, for whoever lives in the time zone of the station.
    pub fn local(&self, at: i64) -> DateTime {
        self.zoned(at).datetime()
    }

    /// This Unix time in ISO 8601, with the offset of the station: `2026-01-05T10:00:00+01:00`.
    pub fn iso(&self, at: i64) -> String {
        self.zoned(at).strftime("%Y-%m-%dT%H:%M:%S%:z").to_string()
    }

    fn zoned(&self, at: i64) -> ZonedDateTime {
        let at = Timestamp::from_second(at).unwrap_or_default();
        // The name was checked when it was saved, unless it comes from the environment.
        at.in_tz(&self.timezone).or_else(|_| at.in_tz("UTC")).expect("UTC always exists")
    }

    /// The Unix time at this distance, in minutes, on the clock of the station: days do not all last 24 hours.
    pub fn later(&self, at: i64, minutes: u32) -> i64 {
        let start = self.local(at - at.rem_euclid(60));
        let later = start.checked_add(i64::from(minutes).minutes()).unwrap_or(start);
        let zoned = later.in_tz(&self.timezone).or_else(|_| later.in_tz("UTC"));
        zoned.map_or(at, |later| later.timestamp().as_second())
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
        assert_eq!(station.later(1_774_252_830, 7 * 1440), 1_774_252_800 + 7 * 86_400 - 3600);
        Ok(())
    }
}
