// SPDX-License-Identifier: AGPL-3.0-only
//! HTTP API and server: a Laravel Rust application backed by SQLite.
//!
//! Only this crate depends on the framework; the others stay independent of it.

mod audience;
mod autodj;
mod backup;
mod config;
mod console;
mod guard;
mod http;
mod library;
mod models;
mod radio;
mod routes;
mod statistics;
pub mod testing;

use laravel::Application;
use laravel::foundation::ApplicationBuilder;
use laravel::time::ToSpan;

/// Only the interface, on the same address, calls the API.
#[laravel::config::section]
fn cors() -> laravel::config::cors::Cors {
    laravel::config::cors::Cors { paths: Vec::new(), ..Default::default() }
}

laravel::db::migrations!(fn migrations = "database/migrations");

pub fn configure() -> ApplicationBuilder {
    Application::configure()
        .with_migrations(migrations())
        .with_services(|app| {
            app.singleton_as(radio::engine);
            app.singleton(audience::service);
            app.singleton(library::service);
            app.singleton(async |_| laravel::Result::Ok(autodj::AutoDj::default()));
            app.singleton(async |_| laravel::Result::Ok(radio::Pulse::default()));
        })
        .with_routing(|routing, _| {
            routing.routes(routes::public).web(routes::api);
        })
        .with_middleware(|middleware, config| {
            // Read the client IP and scheme from them.
            middleware.trust_proxies(&config.section::<config::Radio>().trusted_proxies);
        })
        .with_auth(|auth, _| {
            auth.session::<laravel::model::Users<models::User>>();
        })
        .with_ticks(|ticks, _| {
            // The first three run for as long as the server does; the interval is the pause after a failure.
            ticks.every(3.seconds(), radio::run_engine).name("engine").immediately().when(|host| host.is_server());
            ticks
                .every(3.seconds(), radio::follow_audience)
                .name("audience")
                .immediately()
                .when(|host| host.is_server());
            ticks.every(3.seconds(), guard::keep_on_air).name("guard").immediately().when(|host| host.is_server());
            ticks.every(1.hour(), backup::daily).name("backup").immediately().when(|host| host.is_server());
            ticks
                .every(1.hour(), statistics::consolidate)
                .name("statistics")
                .immediately()
                .when(|host| host.is_server());
            ticks.every(10.minutes(), radio::scan_library).name("library").immediately().when(|host| host.is_server());
        })
}
