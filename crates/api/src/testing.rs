// SPDX-License-Identifier: AGPL-3.0-only
//! Builds isolated applications for tests, each with its own SQLite database.

pub use crate::models::User;

use crate::models::Role;
use laravel::Application;
use laravel::foundation::ApplicationBuilder;
use laravel::model::create;

pub fn configure() -> ApplicationBuilder {
    crate::configure()
        .for_testing(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."))
        .with_envs([
            ("APP_ENV", "testing"),
            ("APP_DEBUG", "false"),
            ("BCRYPT_ROUNDS", "4"),
            ("DB_CONNECTION", "sqlite"),
            ("DATABASE_URL", "sqlite::memory:"),
            ("CACHE_STORE", "memory"),
            ("QUEUE_CONNECTION", "sync"),
            ("SESSION_DRIVER", "memory"),
            ("STATION_NAME", "Test radio"),
            ("ICECAST_SOURCE_PASSWORD", "source"),
            ("ICECAST_ADMIN_PASSWORD", "admin"),
        ])
        .refresh_database()
}

pub fn create() -> Application {
    configure().create()
}

/// Someone signed in, for `acting_as`.
pub async fn admin() -> laravel::Result<User> {
    someone(Role::Admin).await
}

pub async fn editor() -> laravel::Result<User> {
    someone(Role::Editor).await
}

async fn someone(role: Role) -> laravel::Result<User> {
    let name = laravel::str::random(8).to_lowercase();
    create!(User { email: format!("{name}@example.com"), name, password: "a long password", role }).await
}

pub fn setup_code() -> &'static str {
    crate::http::auth::setup_code()
}
