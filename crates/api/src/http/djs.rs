// SPDX-License-Identifier: AGPL-3.0-only
use crate::models::{Dj, Station};
use laravel::http::Created;
use laravel::http::NoContent;
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::validation::Sometimes;

#[laravel::input(fills = Dj)]
#[validate(authenticated)]
pub struct NewDj {
    #[validate(required, max_length(100))]
    name: String,
    #[validate(required, alpha_dash, max_length(50), unique(Dj::username, filter = Dj::station_id.eq(route::<Station>())))]
    username: String,
    #[validate(required, min_length(10), max_length(72))]
    password: String,
}

#[laravel::input(fills = Dj)]
#[validate(authenticated)]
pub struct EditDj {
    #[validate(required, max_length(100))]
    name: Sometimes<String>,
    #[validate(required, alpha_dash, max_length(50), unique(Dj::username, ignore = route("dj"), filter = Dj::station_id.eq(route::<Station>())))]
    username: Sometimes<String>,
    #[validate(required, min_length(10), max_length(72))]
    password: Sometimes<String>,
    enabled: Sometimes<bool>,
}

pub async fn index(station: Station) -> laravel::Result<Json<Vec<Dj>>> {
    Ok(Json(Dj::query().filter(Dj::station_id.eq(station.id)).order_by(Dj::name.asc()).get().await?))
}

pub async fn store(station: Station, Valid(input): Valid<NewDj>) -> laravel::Result<Created<Dj>> {
    Ok(Created(create!(Dj { station_id: station.id, ..input }).await?))
}

pub async fn update(mut dj: Dj, Valid(input): Valid<EditDj>) -> laravel::Result<Json<Dj>> {
    update!(dj { ..input }).await?;
    Ok(Json(dj))
}

pub async fn destroy(dj: Dj) -> laravel::Result<NoContent> {
    dj.delete().await?;
    Ok(NoContent)
}
