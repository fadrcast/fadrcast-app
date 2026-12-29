// SPDX-License-Identifier: AGPL-3.0-only
//! Builds isolated applications for tests, each with its own SQLite database.

pub use crate::models::{Role, Station, User};

use crate::accounts::{self, NewAccount};
use crate::config::Radio;
use crate::models::Member;
use laravel::Application;
use laravel::foundation::ApplicationBuilder;
use laravel::model::create;
use std::path::PathBuf;

/// The smallest image there is, as GIF.
pub const PIXEL: &[u8] =
    b"GIF89a\x01\0\x01\0\x80\x01\0\0\0\0\xff\xff\xff!\xf9\x04\x01\0\0\x01\0,\0\0\0\0\x01\0\x01\0\0\x02\x02L\x01\0;";

/// For an application built by hand: its assistants' tools have nothing to call.
pub fn configure() -> ApplicationBuilder {
    isolate(crate::configure(Default::default()))
}

fn isolate(builder: ApplicationBuilder) -> ApplicationBuilder {
    // Stations create folders.
    let folder = std::env::temp_dir().join(format!("fadrcast-tests-{}", std::process::id()));
    builder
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
            ("DATA_PATH", &folder.join("data").to_string_lossy()),
            ("MEDIA_PATH", &folder.join("media").to_string_lossy()),
        ])
        .refresh_database()
}

/// With a server for e-mails, which `mail::fake` replaces.
pub fn create_with_mail() -> Application {
    built(|builder| builder.with_envs([("SMTP_HOST", "localhost"), ("APP_URL", "https://radio.test")]))
}

pub fn create() -> Application {
    built(|builder| builder)
}

fn built(adjust: impl FnOnce(ApplicationBuilder) -> ApplicationBuilder) -> Application {
    crate::build(|builder| adjust(isolate(builder))).unwrap_or_else(|error| panic!("{error}"))
}

/// The first station, which comes with the first account.
pub async fn station() -> laravel::Result<Station> {
    if let Some(station) = Station::query().first().await? {
        return Ok(station);
    }
    account("ada", true).await?;
    Station::query().first_or_fail().await
}

/// Where the files of the first station are.
pub async fn music_folder() -> laravel::Result<PathBuf> {
    let station = station().await?;
    Ok(laravel::config().section::<Radio>().media.join(station.folder))
}

/// Someone who owns the team of the first station and manages the server, for `acting_as`.
pub async fn admin() -> laravel::Result<User> {
    station().await?;
    User::query().filter(User::is_admin.eq(true)).first_or_fail().await
}

/// Someone else in that team.
pub async fn editor() -> laravel::Result<User> {
    member(Role::Editor).await
}

pub async fn member(role: Role) -> laravel::Result<User> {
    let team_id = station().await?.team_id;
    let user = account(&laravel::str::random(8).to_lowercase(), false).await?;
    create!(Member { team_id, user_id: user.id, role }).await?;
    Ok(user)
}

/// Someone who is in no other team than their own.
pub async fn stranger() -> laravel::Result<User> {
    station().await?;
    account(&laravel::str::random(8).to_lowercase(), false).await
}

async fn account(name: &str, is_admin: bool) -> laravel::Result<User> {
    let (name, email) = (name.to_owned(), format!("{name}@example.com"));
    accounts::create(NewAccount { name, email, password: "a long password".into(), is_admin }).await
}

pub fn setup_code() -> &'static str {
    crate::http::auth::setup_code()
}
