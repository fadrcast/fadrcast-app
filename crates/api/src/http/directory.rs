// SPDX-License-Identifier: AGPL-3.0-only
use crate::config::Radio;
use crate::models::{Directory, Listing, Station};
use laravel::db::Json as Stored;
use laravel::model::update;
use laravel::prelude::*;
use laravel::validation::invalid;
use serde::Serialize;

#[derive(Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "api.ts"))]
pub struct DirectoryDetails {
    #[serde(flatten)]
    directory: Directory,
    /// The address of the stream to give to a directory. Nothing: the server does not know its public address.
    public_url: Option<String>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct Description {
    #[validate(required)]
    listing: Listing,
    #[validate(max_length(255))]
    website: Option<String>,
    #[validate(max_length(200))]
    genres: Option<String>,
    country: Option<String>,
    #[validate(max_length(100))]
    languages: Option<String>,
    #[validate(max_length(255))]
    logo: Option<String>,
}

fn details(station: &Station) -> DirectoryDetails {
    DirectoryDetails {
        directory: station.directory.as_ref().map(|directory| directory.0.clone()).unwrap_or_default(),
        public_url: laravel::config().section::<Radio>().public_stream_url(&station.mount),
    }
}

pub async fn show(station: Station) -> Json<DirectoryDetails> {
    Json(details(&station))
}

/// Said by the stream the next time it goes on air.
pub async fn update(mut station: Station, Valid(input): Valid<Description>) -> laravel::Result<Json<DirectoryDetails>> {
    let text = |value: Option<String>| value.unwrap_or_default().trim().to_owned();
    let Description { listing, website, genres, country, languages, logo } = input;
    let (website, logo, country) = (text(website), text(logo), text(country));

    let is_link = |link: &str| {
        link.is_empty()
            || (link.starts_with("https://") || link.starts_with("http://"))
                && !link.contains(|c: char| c.is_whitespace() || c.is_control())
    };
    if !is_link(&website) {
        invalid!(website => "Expected an address starting with https:// or http://.");
    }
    if !is_link(&logo) {
        invalid!(logo => "Expected an address starting with https:// or http://.");
    }
    if !(country.is_empty() || country.len() == 2 && country.bytes().all(|byte| byte.is_ascii_uppercase())) {
        invalid!(country => "Expected a code of two capital letters, such as FR.");
    }
    let genres = list(&text(genres));
    // Each of these values ends up in a header of one line.
    if genres.contains(char::is_control) {
        invalid!(genres => "Expected words separated by commas.");
    }
    let languages = list(&text(languages).to_lowercase());
    let is_code = |code: &str| (2..=3).contains(&code.len()) && code.bytes().all(|byte| byte.is_ascii_lowercase());
    if !(languages.is_empty() || languages.split(',').all(is_code)) {
        invalid!(languages => "Expected codes such as fr or en, separated by commas.");
    }

    let directory = Stored(Directory { listing, website, genres, country, languages, logo });
    update!(station { directory: Some(directory) }).await?;
    Ok(Json(details(&station)))
}

/// `a , b,,c` becomes `a,b,c`.
fn list(values: &str) -> String {
    values.split(',').map(str::trim).filter(|value| !value.is_empty()).collect::<Vec<_>>().join(",")
}
