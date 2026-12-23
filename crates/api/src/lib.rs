//! HTTP API: a Laravel Rust application backed by SQLite.
//!
//! Only this crate depends on the framework; `core`, `engine` and `stats` stay independent of it.

mod routes;
pub mod testing;

use laravel::Application;
use laravel::foundation::ApplicationBuilder;

pub fn configure() -> ApplicationBuilder {
    Application::configure().with_routing(|routing, _| {
        routing.routes(routes::routes);
    })
}
