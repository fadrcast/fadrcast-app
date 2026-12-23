// SPDX-License-Identifier: AGPL-3.0-only
use crate::channels::Channels;
use crate::models::{Playlist, Slot, Station};
use laravel::http::Created;
use laravel::http::NoContent;
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::validation::invalid;

#[laravel::input(fills = Slot)]
#[validate(authenticated)]
pub struct SlotInput {
    #[validate(required, exists(Playlist::id, filter = Playlist::station_id.eq(route::<Station>())))]
    playlist_id: i64,
    /// From 0 (Monday) to 6 (Sunday).
    #[validate(required, max_items(7))]
    days: Vec<u8>,
    /// Minutes since midnight. An end at or before the start is on the next day.
    #[validate(required, between(0, 1439))]
    starts_at: i64,
    #[validate(required, between(0, 1440))]
    ends_at: i64,
    #[serde(default)]
    on_time: bool,
}

pub async fn index(station: Station) -> laravel::Result<Json<Vec<Slot>>> {
    let slots = Slot::query().filter(Slot::station_id.eq(station.id)).order_by(Slot::starts_at.asc()).get().await?;
    Ok(Json(slots))
}

pub async fn store(
    channels: Inject<Channels>,
    station: Station,
    Valid(input): Valid<SlotInput>,
) -> laravel::Result<Created<Slot>> {
    check(&input, station.id, None).await?;
    let slot = create!(Slot { station_id: station.id, ..input }).await?;
    channels.of(&station).refresh();
    Ok(Created(slot))
}

pub async fn update(
    channels: Inject<Channels>,
    station: Station,
    mut slot: Slot,
    Valid(input): Valid<SlotInput>,
) -> laravel::Result<Json<Slot>> {
    check(&input, slot.station_id, Some(slot.id)).await?;
    update!(slot { ..input }).await?;
    channels.of(&station).refresh();
    Ok(Json(slot))
}

pub async fn destroy(channels: Inject<Channels>, station: Station, slot: Slot) -> laravel::Result<NoContent> {
    slot.delete().await?;
    channels.of(&station).refresh();
    Ok(NoContent)
}

/// Two slots never overlap: what is on air at a given time leaves no doubt.
async fn check(input: &SlotInput, station_id: i64, itself: Option<i64>) -> laravel::Result<()> {
    let hours = fadrcast_schedule::Slot {
        days: input.days.clone(),
        starts_at: input.starts_at as u32,
        ends_at: input.ends_at as u32,
    };
    if !hours.is_valid() {
        invalid!(days => "Each day is a number from 0 (Monday) to 6 (Sunday), and comes once.");
    }
    for other in Slot::query().filter(Slot::station_id.eq(station_id)).get().await? {
        if Some(other.id) != itself && hours.overlaps(&other.hours()) {
            let playlist = Playlist::find_or_fail(other.playlist_id).await?;
            invalid!(starts_at => format!("It overlaps a slot of the playlist {}.", playlist.name));
        }
    }
    Ok(())
}
