//! Builds isolated applications for tests, each with its own SQLite database.

use laravel::Application;
use laravel::foundation::ApplicationBuilder;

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
