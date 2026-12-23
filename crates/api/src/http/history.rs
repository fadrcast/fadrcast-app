// SPDX-License-Identifier: AGPL-3.0-only
use crate::models::{Play, Station};
use laravel::pagination::Paginator;
use laravel::prelude::*;

/// What went on air, the most recent first.
pub async fn index() -> laravel::Result<Json<Paginator<Play>>> {
    let station = Station::current().await?;
    let plays = Play::query().filter(Play::station_id.eq(station.id)).order_by(Play::id.desc()).paginate(50).await?;
    Ok(Json(plays))
}
