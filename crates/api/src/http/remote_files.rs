// SPDX-License-Identifier: AGPL-3.0-only
//! Files of the library that come from an address.

use crate::feeds::{Feeds, Job};
use crate::models::{RemoteFile, Station};
use fadrcast_schedule::Period;
use laravel::http::{Created, NoContent};
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::time::civil::Date;
use laravel::validation::invalid;
use serde::Serialize;

/// Each one is looked at again and again.
const MAX_FILES: u64 = 500;

#[laravel::input]
#[validate(authenticated)]
pub struct NewFile {
    #[validate(required, max_length(2000))]
    url: String,
    /// Nothing: what the file says.
    #[validate(max_length(255))]
    title: Option<String>,
    /// Minutes between two looks at the address. Nothing: never again.
    #[validate(between(5, 1440))]
    every: Option<i64>,
    starts_on: Option<Date>,
    ends_on: Option<Date>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct EditFile {
    #[validate(required, max_length(2000))]
    url: String,
    #[validate(between(5, 1440))]
    every: Option<i64>,
}

#[derive(Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "api.ts"))]
pub struct RemoteLine {
    #[serde(flatten)]
    file: RemoteFile,
    /// Whether it is being read now.
    is_busy: bool,
}

fn line(feeds: &Feeds, file: RemoteFile) -> RemoteLine {
    RemoteLine { is_busy: file.checked_at.is_none() || feeds.is_busy(Job::File(file.id)), file }
}

/// The address, if there is an audio file there.
async fn probe(feeds: &Feeds, url: &str) -> laravel::Result<String> {
    let address = match feeds.fetcher.address(url) {
        Ok(address) => address,
        Err(error) => invalid!(url => error),
    };
    match feeds.fetcher.probe(&address).await {
        Ok(()) => Ok(address),
        Err(error) => invalid!(url => error),
    }
}

pub async fn index(feeds: Inject<Feeds>, station: Station) -> laravel::Result<Json<Vec<RemoteLine>>> {
    let files =
        RemoteFile::query().filter(RemoteFile::station_id.eq(station.id)).order_by(RemoteFile::id.desc()).get().await?;
    Ok(Json(files.into_iter().map(|file| line(&feeds, file)).collect()))
}

/// The file arrives in the background.
pub async fn store(
    feeds: Inject<Feeds>,
    station: Station,
    Valid(input): Valid<NewFile>,
) -> laravel::Result<Created<RemoteLine>> {
    if RemoteFile::query().filter(RemoteFile::station_id.eq(station.id)).count().await? >= MAX_FILES {
        return Err(laravel::abort_with(409, "This station follows all the addresses it can: delete one first."));
    }
    let period = Period { starts_on: input.starts_on, ends_on: input.ends_on, ..Period::default() };
    if !period.is_valid() {
        invalid!(ends_on => "The last day comes before the first one.");
    }
    let url = probe(&feeds, &input.url).await?;
    let periods = if period == Period::default() { Vec::new() } else { vec![period] };
    let title = input.title.map(|title| title.trim().to_owned()).filter(|title| !title.is_empty());
    let file = create!(RemoteFile { station_id: station.id, url, title, periods, every: input.every }).await?;
    feeds.wake();
    Ok(Created(line(&feeds, file)))
}

pub async fn update(
    feeds: Inject<Feeds>,
    _station: Station,
    mut remote_file: RemoteFile,
    Valid(input): Valid<EditFile>,
) -> laravel::Result<Json<RemoteLine>> {
    if input.url.trim() != remote_file.url {
        let url = probe(&feeds, &input.url).await?;
        update!(remote_file { url, etag: None::<String>, last_modified: None::<String>, checked_at: None::<i64> })
            .await?;
    }
    update!(remote_file { every: input.every }).await?;
    feeds.wake();
    Ok(Json(line(&feeds, remote_file)))
}

/// Look at the address now.
pub async fn check(feeds: Inject<Feeds>, mut remote_file: RemoteFile) -> laravel::Result<Json<RemoteLine>> {
    update!(remote_file { checked_at: None::<i64> }).await?;
    feeds.wake();
    Ok(Json(line(&feeds, remote_file)))
}

/// Stop following an address. The file that came from it stays.
pub async fn destroy(remote_file: RemoteFile) -> laravel::Result<NoContent> {
    remote_file.delete().await?;
    Ok(NoContent)
}
