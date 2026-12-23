//! HTTP API and server: a Laravel Rust application backed by SQLite.
//!
//! Only this crate depends on the framework; `core`, `engine` and `stats` stay independent of it.

mod audience;
mod config;
mod console;
mod http;
mod models;
mod radio;
mod routes;
pub mod testing;

use laravel::Application;
use laravel::foundation::ApplicationBuilder;
use laravel::time::ToSpan;

laravel::db::migrations!(fn migrations = "database/migrations");

pub fn configure() -> ApplicationBuilder {
    Application::configure()
        .with_migrations(migrations())
        .with_services(|app| {
            app.singleton_as(radio::engine);
            app.singleton(audience::service);
        })
        .with_routing(|routing, _| {
            routing.routes(routes::public).api(routes::api);
        })
        .with_middleware(|middleware, _| {
            // The reverse proxy runs on the same machine: read the client IP and scheme from it.
            middleware.trust_proxies(["127.0.0.1"]);
        })
        .with_ticks(|ticks, _| {
            // Both run for as long as the server does; the interval is the pause after a failure.
            ticks.every(3.seconds(), radio::run_engine).name("engine").immediately().when(|host| host.is_server());
            ticks
                .every(3.seconds(), radio::follow_audience)
                .name("audience")
                .immediately()
                .when(|host| host.is_server());
        })
}
