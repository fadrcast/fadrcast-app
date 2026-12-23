// SPDX-License-Identifier: AGPL-3.0-only
use crate::guard;
use crate::http::auth::{self, admins_only};
use crate::http::{
    djs, engine, events, history, interface, library, now, playlists, slots, station, statistics, tracks, users,
};
use laravel::auth::Authenticate;
use laravel::http::middleware::LimitUploads;
use laravel::prelude::*;
use serde_json::json;

/// Without session.
pub fn public(route: &mut Router) {
    route.get("/health", health);
    route.get("/health/stream", guard::health);
    // Everything else is a file or a page of the interface.
    route.fallback(interface::show);
}

/// With session and protection against forged requests. A test checks that guests are refused everywhere
/// except on the routes of `guests`.
pub fn api(route: &mut Router) {
    route.prefix("/api").group(|route| {
        guests(route);
        route.middleware(Authenticate).group(|route| {
            editors(route);
            route.middleware(admins_only).group(admins);
        });
    });
}

fn guests(route: &mut Router) {
    route.get("/session", auth::session);
    route.post("/session", auth::login);
    route.post("/setup", auth::setup);
}

fn editors(route: &mut Router) {
    route.delete("/session", auth::logout);
    route.put("/password", auth::change_password);

    route.get("/now", now::show);
    route.get("/events", events::follow);
    route.get("/history", history::index);
    route.get("/engine", engine::status);
    route.post("/engine/skip", engine::skip);

    route.get("/library/scan", library::status);
    route.post("/library/scan", library::scan);
    route.post("/library/files", library::upload).middleware(LimitUploads::megabytes(500));
    route.get("/tracks", tracks::index);
    route.get("/tracks/{track}", tracks::show);
    route.patch("/tracks/{track}", tracks::update);
    route.delete("/tracks/{track}", tracks::destroy);

    route.get("/playlists", playlists::index);
    route.post("/playlists", playlists::store);
    route.get("/playlists/{playlist}", playlists::show);
    route.patch("/playlists/{playlist}", playlists::update);
    route.delete("/playlists/{playlist}", playlists::destroy);
    route.put("/playlists/{playlist}/tracks", playlists::replace_tracks);
    route.post("/playlists/{playlist}/tracks", playlists::add_tracks);

    route.get("/slots", slots::index);
    route.post("/slots", slots::store);
    route.put("/slots/{slot}", slots::update);
    route.delete("/slots/{slot}", slots::destroy);

    route.get("/station", station::show);

    route.get("/statistics", statistics::audience);
    route.get("/statistics/programming", statistics::programming);
}

fn admins(route: &mut Router) {
    route.post("/engine/start", engine::start);
    route.post("/engine/stop", engine::stop);
    route.patch("/station", station::update);

    route.get("/djs", djs::index);
    route.post("/djs", djs::store);
    route.patch("/djs/{dj}", djs::update);
    route.delete("/djs/{dj}", djs::destroy);

    route.get("/users", users::index);
    route.post("/users", users::store);
    route.patch("/users/{user}", users::update);
    route.delete("/users/{user}", users::destroy);
}

async fn health() -> Json<serde_json::Value> {
    Json(json!({ "status": "ok", "version": env!("CARGO_PKG_VERSION") }))
}
