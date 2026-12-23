// SPDX-License-Identifier: AGPL-3.0-only
use crate::autodj::AutoDj;
use crate::models::{Playlist, Slot, Station};
use laravel::http::Created;
use laravel::http::NoContent;
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::validation::invalid;

#[laravel::input(fills = Slot)]
#[validate(authenticated)]
pub struct SlotInput {
    #[validate(required, exists(Playlist::id))]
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

pub async fn index() -> laravel::Result<Json<Vec<Slot>>> {
    let station = Station::current().await?;
    let slots = Slot::query().filter(Slot::station_id.eq(station.id)).order_by(Slot::starts_at.asc()).get().await?;
    Ok(Json(slots))
}

pub async fn store(autodj: Inject<AutoDj>, Valid(input): Valid<SlotInput>) -> laravel::Result<Created<Slot>> {
    let station = Station::current().await?;
    check(&input, station.id, None).await?;
    let slot = create!(Slot { station_id: station.id, ..input }).await?;
    autodj.refresh();
    Ok(Created(slot))
}

pub async fn update(
    autodj: Inject<AutoDj>,
    mut slot: Slot,
    Valid(input): Valid<SlotInput>,
) -> laravel::Result<Json<Slot>> {
    check(&input, slot.station_id, Some(slot.id)).await?;
    update!(slot { ..input }).await?;
    autodj.refresh();
    Ok(Json(slot))
}

pub async fn destroy(autodj: Inject<AutoDj>, slot: Slot) -> laravel::Result<NoContent> {
    slot.delete().await?;
    autodj.refresh();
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
