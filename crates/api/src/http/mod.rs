// SPDX-License-Identifier: AGPL-3.0-only
pub mod auth;
pub mod clocks;
pub mod compression;
pub mod covers;
pub mod directory;
pub mod djs;
pub mod engine;
pub mod events;
pub mod geo;
pub mod history;
pub mod interface;
pub mod interruptions;
pub mod invitations;
pub mod keys;
pub mod library;
pub mod now;
pub mod playlists;
pub mod podcasts;
pub mod points;
pub mod public;
pub mod registration;
pub mod remote_files;
pub mod server;
pub mod simulation;
pub mod slots;
pub mod standby;
pub mod stations;
pub mod statistics;
pub mod teams;
pub mod tracks;
pub mod upcoming;
pub mod updates;
pub mod users;

use fadrcast_core::Error;

/// Errors of the domain as HTTP answers: `{"message": "..."}`, the format of the whole API.
pub fn api_error(error: Error) -> laravel::Error {
    let status = match &error {
        Error::Busy | Error::Full(_) => 409,
        Error::Config(_) => 422,
        Error::Engine(_) => 503,
        Error::Storage(_) => return error.into(),
    };
    let message = match error {
        Error::Engine(message) | Error::Config(message) => message,
        other => other.to_string(),
    };
    laravel::abort_with(status, message)
}
