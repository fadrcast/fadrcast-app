// SPDX-License-Identifier: AGPL-3.0-only
use super::api_error;
use crate::channels::Channels;
use crate::library::ScanStatus;
use crate::models::Station;
use laravel::http::Created;
use laravel::http::UploadedFile;
use laravel::prelude::*;
use laravel::validation::invalid;
use serde::Serialize;

#[laravel::input]
#[validate(authenticated)]
pub struct Upload {
    #[validate(required, max_items(50))]
    files: Vec<UploadedFile>,
}

#[derive(Serialize)]
pub struct Received {
    /// Paths in the music folder.
    files: Vec<String>,
}

pub async fn status(channels: Inject<Channels>, station: Station) -> Json<ScanStatus> {
    Json(channels.of(&station).library.status())
}

pub async fn scan(channels: Inject<Channels>, station: Station) -> laravel::Result<Json<ScanStatus>> {
    let library = channels.of(&station).library.clone();
    library.start()?;
    Ok(Json(library.status()))
}

/// Receive music files, then scan the library.
pub async fn upload(
    channels: Inject<Channels>,
    station: Station,
    Valid(input): Valid<Upload>,
) -> laravel::Result<Created<Received>> {
    let library = channels.of(&station).library.clone();
    let files: Vec<_> =
        input.files.iter().map(|file| (file.client_name().to_owned(), file.path().to_owned())).collect();
    let stored = laravel::task::spawn_blocking({
        let library = library.clone();
        move || files.into_iter().map(|(name, path)| library.receive(&name, &path)).collect::<Vec<_>>()
    })
    .await?;
    if stored.iter().any(Result::is_ok) {
        library.start()?;
    }
    // Those that are fine are kept, even when another one is refused.
    let mut files = Vec::new();
    for file in stored {
        match file {
            Ok(path) => files.push(path),
            Err(fadrcast_core::Error::Config(message)) => invalid!(files => message),
            Err(error) => return Err(api_error(error)),
        }
    }
    Ok(Created(Received { files }))
}
