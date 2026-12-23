// SPDX-License-Identifier: AGPL-3.0-only
use laravel::db::Json;
use laravel::model::model;
use laravel::time::Timestamp;

/// A playlist at a time of the week.
#[model]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "api.ts"))]
pub struct Slot {
    pub id: i64,
    pub station_id: i64,
    pub playlist_id: i64,
    /// From 0 (Monday) to 6 (Sunday).
    #[cfg_attr(test, ts(type = "number[]"))]
    pub days: Json<Vec<u8>>,
    /// Minutes since midnight.
    pub starts_at: i64,
    pub ends_at: i64,
    /// Cut the track on air when the slot starts.
    #[default]
    pub on_time: bool,
    #[cfg_attr(test, ts(type = "string | null"))]
    pub created_at: Option<Timestamp>,
    #[cfg_attr(test, ts(type = "string | null"))]
    pub updated_at: Option<Timestamp>,
}

impl Slot {
    pub fn hours(&self) -> fadrcast_schedule::Slot {
        fadrcast_schedule::Slot {
            days: self.days.0.clone(),
            starts_at: self.starts_at as u32,
            ends_at: self.ends_at as u32,
        }
    }

    /// The slot on air at this minute of the week.
    pub async fn at(station_id: i64, minute: u32) -> laravel::Result<Option<Self>> {
        let slots = Self::query().filter(Self::station_id.eq(station_id)).get().await?;
        Ok(slots.into_iter().find(|slot| slot.hours().covers(minute)))
    }
}
