// SPDX-License-Identifier: AGPL-3.0-only
use crate::autodj::AutoDj;
use crate::models::{JingleUnit, Playlist, Station};
use laravel::model::update;
use laravel::prelude::*;
use laravel::time::tz::TimeZone;
use laravel::validation::{Sometimes, invalid};

#[laravel::input(fills = Station)]
#[validate(authenticated)]
pub struct Settings {
    #[validate(required, max_length(255))]
    name: Sometimes<String>,
    #[validate(required)]
    timezone: Sometimes<String>,
    #[validate(exists(Playlist::id))]
    playlist_id: Sometimes<Option<i64>>,
    #[validate(required, between(0.0, 15.0))]
    crossfade: Sometimes<f64>,
    normalize: Sometimes<bool>,
    #[validate(exists(Playlist::id))]
    jingle_playlist_id: Sometimes<Option<i64>>,
    #[validate(required, between(1, 1440))]
    jingle_every: Sometimes<i64>,
    jingle_unit: Sometimes<JingleUnit>,
}

pub async fn show() -> laravel::Result<Json<Station>> {
    Ok(Json(Station::current().await?))
}

pub async fn update(autodj: Inject<AutoDj>, Valid(input): Valid<Settings>) -> laravel::Result<Json<Station>> {
    if let Sometimes::Present(timezone) = &input.timezone
        && TimeZone::get(timezone).is_err()
    {
        invalid!(timezone => "This time zone does not exist. Expected a name such as Europe/Paris.");
    }
    let mut station = Station::current().await?;
    update!(station { ..input }).await?;
    autodj.refresh();
    Ok(Json(station))
}
