// SPDX-License-Identifier: AGPL-3.0-only
//! What is decided for the whole server.

use crate::mail;
use crate::models::{Installation, Registration};
use laravel::model::update;
use laravel::prelude::*;
use laravel::validation::invalid;
use serde::Serialize;

#[derive(Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "api.ts"))]
pub struct ServerSettings {
    registration: Registration,
    /// Whether it can send e-mails.
    mail: bool,
}

#[laravel::input(fills = Installation)]
#[validate(authenticated)]
pub struct EditServer {
    #[validate(required)]
    registration: Registration,
}

pub async fn show() -> laravel::Result<Json<ServerSettings>> {
    let Installation { registration, .. } = Installation::current().await?;
    Ok(Json(ServerSettings { registration, mail: mail::enabled() }))
}

pub async fn update(Valid(input): Valid<EditServer>) -> laravel::Result<Json<ServerSettings>> {
    if input.registration == Registration::Open && !mail::enabled() {
        invalid!(registration => "Addresses are checked by e-mail: set SMTP_HOST first.");
    }
    let mut installation = Installation::current().await?;
    update!(installation { ..input }).await?;
    show().await
}
