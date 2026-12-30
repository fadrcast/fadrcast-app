// SPDX-License-Identifier: AGPL-3.0-only
use super::Station;
use fadrcast_engine::Kind;
use fadrcast_library::{Loudness, Points};
use fadrcast_schedule::Period;
use laravel::db::{self, Condition, Json};
use laravel::model::model;
use laravel::prelude::*;
use laravel::time::civil::Date;
use serde::{Deserialize, Serialize};

/// Loudness every track is brought to, in LUFS: usual for web radio, and it leaves room for peaks.
pub const LOUDNESS: f64 = -16.;

/// A file of the music folder.
#[model]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "api.ts"))]
pub struct Track {
    pub id: i64,
    #[serde(skip)]
    pub station_id: i64,
    /// Relative to the music folder of the station.
    pub path: String,
    #[default]
    pub category: Category,
    /// When an ad or a podcast may go on air. Empty: always.
    #[default]
    #[cfg_attr(test, ts(as = "Vec<Period>"))]
    pub periods: Json<Vec<Period>>,
    pub title: String,
    pub artist: Option<String>,
    pub album: Option<String>,
    pub genre: Option<String>,
    #[default]
    pub duration_ms: i64,
    /// In LUFS.
    pub loudness: Option<f64>,
    /// In dBTP.
    pub peak: Option<f64>,
    /// Where it starts, lets the next one start and ends.
    #[default]
    #[cfg_attr(test, ts(as = "Points"))]
    pub points: Json<Points>,
    /// Those the last scan suggested.
    #[default]
    #[cfg_attr(test, ts(as = "Points"))]
    pub points_found: Json<Points>,
    /// Those chosen by hand: a scan leaves them alone, even the empty ones.
    #[default]
    #[cfg_attr(test, ts(as = "Vec<Point>"))]
    pub points_by_hand: Json<Vec<Point>>,
    /// Whether a scan looked for its points.
    #[default]
    #[serde(skip)]
    pub analysed: bool,
    pub size: i64,
    pub modified_at: i64,
    #[serde(skip)]
    pub fingerprint: String,
    /// Name of its image.
    pub cover: Option<String>,
    /// `file` when a scan looked for it, `hand` when someone chose it: a scan leaves it alone.
    #[serde(skip)]
    pub cover_source: Option<String>,
    /// Why the file cannot be played.
    pub error: Option<String>,
    #[default]
    pub missing: bool,
    /// Corrected by hand: a scan leaves the texts alone.
    #[default]
    pub edited: bool,
    pub chosen_at: Option<i64>,
    pub added_at: i64,
}

impl Track {
    pub fn is_playable() -> Condition {
        Self::missing.eq(false) & Self::error.is_null()
    }

    /// Whether the dates of one of its periods include this day.
    pub fn is_current(day: Date) -> Condition {
        db::raw!(
            "(periods = '[]' OR EXISTS (SELECT 1 FROM json_each(periods)
             WHERE coalesce(value ->> 'starts_on', '') <= {day} AND coalesce(value ->> 'ends_on', '9999') >= {day}))"
        )
        .into()
    }

    pub fn is_upcoming(day: Date) -> Condition {
        db::raw!("EXISTS (SELECT 1 FROM json_each(periods) WHERE value ->> 'starts_on' > {day})").into()
    }
}

impl Track {
    /// Correction of its volume on this station, in decibels.
    pub fn gain(&self, station: &Station) -> f64 {
        match self.peak {
            Some(peak) if station.normalize => {
                Loudness { integrated: self.loudness, peak, duration_ms: self.duration_ms }.gain(LOUDNESS)
            }
            _ => 0.,
        }
    }

    /// The part of the file that goes on air, in seconds. Without an end, it is the end of the file.
    pub fn played(&self) -> (f64, Option<f64>) {
        let points = self.points.within(self.duration_ms);
        (points.start.unwrap_or(0) as f64 / 1000., points.end.map(|end| end as f64 / 1000.))
    }

    /// Duration of what goes on air, between its start and its end.
    pub fn played_ms(&self) -> i64 {
        played_ms(&self.points, self.duration_ms)
    }
}

/// Duration of what goes on air of a file with these points.
pub fn played_ms(points: &Points, duration_ms: i64) -> i64 {
    let points = points.within(duration_ms);
    points.end.unwrap_or(duration_ms) - points.start.unwrap_or(0)
}

/// One of the points of a track.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "api.ts"))]
pub enum Point {
    Start,
    Intro,
    Next,
    End,
}

/// The points in use: those chosen by hand, and those suggested where they agree with them.
pub fn merge(chosen: Points, by_hand: &[Point], found: Points, duration_ms: i64) -> Points {
    let pick = |point, chosen, found| if by_hand.contains(&point) { chosen } else { found };
    let merged = Points {
        start: pick(Point::Start, chosen.start, found.start),
        intro: pick(Point::Intro, chosen.intro, found.intro),
        next: pick(Point::Next, chosen.next, found.next),
        end: pick(Point::End, chosen.end, found.end),
    };
    let sound = merged.within(duration_ms);
    Points {
        start: pick(Point::Start, chosen.start, sound.start),
        intro: pick(Point::Intro, chosen.intro, sound.intro),
        next: pick(Point::Next, chosen.next, sound.next),
        end: pick(Point::End, chosen.end, sound.end),
    }
}

/// What a file is for, and so where it may go on air.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "api.ts"))]
pub enum Category {
    #[default]
    Music,
    /// Jingles and promos.
    Jingle,
    Podcast,
    Ad,
    /// Only plays when something is about to start on time, and nothing else is short enough.
    Filler,
}

impl Category {
    pub const ALL: [Self; 5] = [Self::Music, Self::Jingle, Self::Podcast, Self::Ad, Self::Filler];

    /// Whether its files have a time to go on air.
    pub fn has_periods(self) -> bool {
        matches!(self, Self::Ad | Self::Podcast)
    }

    /// Subfolder of the music folder where new files belong to this category.
    pub fn folder(self) -> &'static str {
        match self {
            Self::Music => "music",
            Self::Jingle => "jingles",
            Self::Podcast => "podcasts",
            Self::Ad => "ads",
            Self::Filler => "fillers",
        }
    }

    /// The category said by the folder of this file, if it says one.
    pub fn of(path: &str) -> Option<Self> {
        let (folder, _) = path.split_once('/')?;
        Self::ALL.into_iter().find(|category| folder.eq_ignore_ascii_case(category.folder()))
    }

    pub fn kind(self) -> Kind {
        match self {
            Self::Music => Kind::Music,
            Self::Jingle => Kind::Jingle,
            Self::Podcast => Kind::Podcast,
            Self::Ad => Kind::Ad,
            Self::Filler => Kind::Filler,
        }
    }
}
