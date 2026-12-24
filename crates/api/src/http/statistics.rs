// SPDX-License-Identifier: AGPL-3.0-only
use crate::listening::{self, Live};
use crate::models::Station;
use crate::statistics::{self, Programming, Report, Unit};
use laravel::prelude::*;
use laravel::time::ToSpan;
use laravel::time::civil::Date;
use laravel::validation::invalid;

/// Days at the station, both included. The last seven by default.
#[laravel::query]
pub struct Period {
    from: Option<Date>,
    to: Option<Date>,
    unit: Option<Unit>,
}

/// Enough to compare years, and little enough to answer quickly.
const LONGEST: i32 = 3 * 366;

impl Period {
    fn bounds(&self, station: &Station) -> laravel::Result<(Date, Date)> {
        let today = station.today();
        let to = self.to.unwrap_or(today).min(today);
        let from = self.from.unwrap_or(to - 6.days());
        if from > to {
            invalid!(from => "The period ends before it starts.");
        }
        if (to - from).get_days() >= LONGEST {
            invalid!(from => "The period is too long.");
        }
        Ok((from, to))
    }
}

pub async fn audience(station: Station, Query(period): Query<Period>) -> laravel::Result<Json<Report>> {
    let (from, to) = period.bounds(&station)?;
    let unit = period.unit.unwrap_or(match (to - from).get_days() {
        0..=31 => Unit::Day,
        32..=183 => Unit::Week,
        _ => Unit::Month,
    });
    Ok(Json(statistics::report(station, from, to, unit).await?))
}

/// Who listens at this moment, without anything that tells who they are.
pub async fn live(station: Station) -> laravel::Result<Json<Live>> {
    Ok(Json(listening::now(&station).await?))
}

pub async fn programming(station: Station, Query(period): Query<Period>) -> laravel::Result<Json<Programming>> {
    let (from, to) = period.bounds(&station)?;
    Ok(Json(statistics::programming(station, from, to).await?))
}
