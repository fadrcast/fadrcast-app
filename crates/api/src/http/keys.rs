// SPDX-License-Identifier: AGPL-3.0-only
use crate::models::{Access, ApiKey, Station, User};
use crate::tokens;
use laravel::http::{Created, NoContent};
use laravel::model::create;
use laravel::prelude::*;
use serde::Serialize;

/// More than anyone needs.
const MAX_KEYS: u64 = 20;

#[laravel::input]
#[validate(authenticated)]
pub struct NewKey {
    #[validate(required, max_length(100))]
    name: String,
    #[serde(default)]
    access: Access,
}

/// The only time the key is shown.
#[derive(Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "api.ts"))]
pub struct NewApiKey {
    #[serde(flatten)]
    key: ApiKey,
    secret: String,
}

pub async fn index(station: Station) -> laravel::Result<Json<Vec<ApiKey>>> {
    Ok(Json(ApiKey::query().filter(ApiKey::station_id.eq(station.id)).order_by(ApiKey::id.asc()).get().await?))
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    station: Station,
    Valid(input): Valid<NewKey>,
) -> laravel::Result<Created<NewApiKey>> {
    if ApiKey::query().filter(ApiKey::station_id.eq(station.id)).count().await? >= MAX_KEYS {
        return Err(laravel::abort_with(409, "This station has all the keys it can have: delete one first."));
    }
    let secret = format!("fdr_{}", tokens::new_token());
    let NewKey { name, access } = input;
    let token = tokens::hash(&secret);
    let key = create!(ApiKey { station_id: station.id, user_id: user.id, name, token, access }).await?;
    Ok(Created(NewApiKey { key, secret }))
}

pub async fn destroy(api_key: ApiKey) -> laravel::Result<NoContent> {
    api_key.delete().await?;
    Ok(NoContent)
}
