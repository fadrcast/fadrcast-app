// SPDX-License-Identifier: AGPL-3.0-only
use crate::models::{Play, Station};
use laravel::pagination::Paginator;
use laravel::prelude::*;
use laravel::time::ToSpan;
use laravel::time::civil::Date;

#[laravel::query]
pub struct Filters {
    /// Days at the station, both included.
    from: Option<Date>,
    to: Option<Date>,
    /// A category, or `live`.
    kind: Option<String>,
    #[default = 50]
    #[validate(between(1, 500))]
    per_page: u64,
}

/// What went on air, the most recent first.
pub async fn index(station: Station, Query(filters): Query<Filters>) -> laravel::Result<Json<Paginator<Play>>> {
    let midnight = |day: Date| Ok::<_, laravel::Error>(day.in_tz(&station.timezone)?.timestamp().as_second());
    let from = filters.from.map(midnight).transpose()?;
    let until = filters.to.map(|day| midnight(day + 1.day())).transpose()?;
    let plays = Play::query()
        .filter(Play::station_id.eq(station.id))
        .when_some(from, |query, from| query.filter(Play::started_at.ge(from)))
        .when_some(until, |query, until| query.filter(Play::started_at.lt(until)))
        .when_some(filters.kind, |query, kind| query.filter(Play::kind.eq(kind)))
        .order_by(Play::id.desc())
        .paginate(filters.per_page)
        .await?;
    Ok(Json(plays))
}
