// SPDX-License-Identifier: AGPL-3.0-only
use crate::channels::Channels;
use crate::models::Station;
use crate::simulation::{self, Simulation};
use laravel::prelude::*;

#[laravel::query]
pub struct Length {
    #[default = 1]
    #[validate(between(1, 7))]
    days: i64,
}

/// What would go on air from now on, if nobody touched anything. Nothing of it does.
pub async fn show(
    channels: Inject<Channels>,
    station: Station,
    Query(Length { days }): Query<Length>,
) -> laravel::Result<Json<Simulation>> {
    let planner = channels.of(&station).autodj.fork().await;
    Ok(Json(simulation::run(&station, channels.media(&station), planner, days * 86_400).await?))
}
