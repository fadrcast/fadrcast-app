// SPDX-License-Identifier: AGPL-3.0-only
//! HTTP API and server: a Laravel Rust application backed by SQLite.
//!
//! Only this crate depends on the framework; the others stay independent of it.

mod accounts;
mod audience;
mod autodj;
mod backup;
mod changelog;
pub mod channels;
mod config;
mod console;
mod covers;
mod feeds;
mod fetch;
mod geo;
mod guard;
mod http;
mod interruptions;
mod library;
mod listening;
mod mail;
mod mcp;
mod models;
mod podcasts;
mod radio;
mod remote_files;
mod routes;
mod simulation;
mod stations;
mod statistics;
pub mod testing;
mod tokens;
mod updates;
mod waveforms;

use laravel::Application;
use laravel::config::cors::{Allowed, Cors};
use laravel::config::mail::MailerConfig;
use laravel::foundation::{ApplicationBuilder, StartupError};
use laravel::http::Method;
use laravel::time::ToSpan;

/// Any site may call the public API. Only the interface, on the same address, calls the rest.
#[laravel::config::section]
fn cors() -> Cors {
    Cors { paths: vec!["api/v1/*".into()], methods: Allowed::Only(vec![Method::GET]), ..Default::default() }
}

laravel::db::migrations!(fn migrations = "database/migrations");

/// The application, set up by `adjust` before it is built. The assistants' endpoint calls the API of this same
/// application, which is why it has to know it once built.
pub fn build(adjust: impl FnOnce(ApplicationBuilder) -> ApplicationBuilder) -> Result<Application, StartupError> {
    let inner = mcp::InProcess::default();
    let application = adjust(configure(inner.clone())).try_create()?;
    inner.set(application.clone().into_router());
    Ok(application)
}

fn configure(inner: mcp::InProcess) -> ApplicationBuilder {
    Application::configure()
        .with_migrations(migrations())
        .with_config(|config, env| {
            config.mail.add_mailer("smtp", MailerConfig::custom("smtp"));
            if env.get::<String>("SMTP_HOST").is_some_and(|host| !host.trim().is_empty()) {
                config.mail.default = "smtp".into();
            }
        })
        .with_services(move |app| {
            app.instance(inner);
            app.instance(mcp::UploadLinks::default());
            app.singleton(channels::live_door);
            app.singleton_as(channels::launcher);
            app.singleton(channels::service);
            app.singleton(audience::service);
            app.singleton(feeds::service);
            app.instance(updates::Updates::default());
            app.mail().extend("smtp", async |app, _| mail::SmtpTransport::new(app.config().section::<mail::Smtp>()));
        })
        .with_routing(|routing, _| {
            routing.routes(routes::public).api(routes::stateless).web(routes::api);
        })
        .with_middleware(|middleware, config| {
            // Read the client IP and scheme from them.
            middleware.trust_proxies(&config.section::<config::Radio>().trusted_proxies);
            middleware.append(laravel::http::layer(http::compression::layer()));
        })
        .with_auth(|auth, _| {
            auth.session::<laravel::model::Users<models::User>>();
        })
        .with_ticks(|ticks, _| {
            // The first five run for as long as the server does; the interval is the pause after a failure.
            ticks.every(3.seconds(), radio::run_stations).name("stations").immediately().when(|host| host.is_server());
            ticks.every(10.seconds(), radio::open_live_door).name("live").immediately().when(|host| host.is_server());
            ticks
                .every(10.seconds(), geo::check_listeners)
                .name("listeners")
                .immediately()
                .when(|host| host.is_server());
            ticks
                .every(3.seconds(), radio::follow_audience)
                .name("audience")
                .immediately()
                .when(|host| host.is_server());
            ticks.every(10.seconds(), feeds::follow).name("feeds").immediately().when(|host| host.is_server());
            ticks.every(10.seconds(), updates::follow).name("updates").immediately().when(|host| host.is_server());
            ticks.every(1.hour(), backup::daily).name("backup").immediately().when(|host| host.is_server());
            ticks.every(1.hour(), covers::sweep).name("covers").immediately().when(|host| host.is_server());
            ticks.every(1.hour(), waveforms::sweep).name("waveforms").when(|host| host.is_server());
            ticks
                .every(1.hour(), statistics::consolidate)
                .name("statistics")
                .immediately()
                .when(|host| host.is_server());
            ticks.every(1.hour(), accounts::forget_old_links).name("links").immediately().when(|host| host.is_server());
            ticks
                .every(10.minutes(), radio::scan_libraries)
                .name("library")
                .immediately()
                .when(|host| host.is_server());
        })
}
