//! HTTP API: a Laravel Rust application backed by SQLite.
//!
//! Only this crate depends on the framework; `core`, `engine` and `stats` stay independent of it.

mod routes;
pub mod testing;

use laravel::Application;
use laravel::foundation::ApplicationBuilder;

pub fn configure() -> ApplicationBuilder {
    Application::configure()
        .with_routing(|routing, _| {
            routing.routes(routes::routes);
        })
        .with_middleware(|middleware, _| {
            // The reverse proxy runs on the same machine: read the client IP and scheme from it.
            middleware.trust_proxies(["127.0.0.1"]);
        })
}
