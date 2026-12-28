// SPDX-License-Identifier: AGPL-3.0-only
//! Whether a station is in the directories. What it says about itself is one of its settings.

use crate::config::Radio;
use crate::models::{Directory, Listing, Station};
use laravel::db::Json as Stored;
use laravel::model::update;
use laravel::prelude::*;
use serde::Serialize;

#[derive(Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "api.ts"))]
pub struct DirectoryDetails {
    listing: Listing,
    /// The address of the stream to give to a directory. Nothing: the server does not know its public address.
    public_url: Option<String>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct Choice {
    #[validate(required)]
    listing: Listing,
}

fn details(station: &Station) -> DirectoryDetails {
    DirectoryDetails {
        listing: station.description().listing,
        public_url: laravel::config().section::<Radio>().public_stream_url(&station.mount),
    }
}

pub async fn show(station: Station) -> Json<DirectoryDetails> {
    Json(details(&station))
}

/// Said by the stream the next time it goes on air.
pub async fn update(mut station: Station, Valid(input): Valid<Choice>) -> laravel::Result<Json<DirectoryDetails>> {
    let directory = Stored(Directory { listing: input.listing, ..station.description() });
    update!(station { directory: Some(directory) }).await?;
    Ok(Json(details(&station)))
}
