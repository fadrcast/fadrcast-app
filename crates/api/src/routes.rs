use crate::http::{djs, engine, history, library, now, playlists, slots, station, tracks};
use laravel::http::middleware::LimitUploads;
use laravel::prelude::*;
use serde_json::json;

pub fn public(route: &mut Router) {
    route.get("/health", health);
}

pub fn api(route: &mut Router) {
    route.get("/now", now::show);
    route.get("/engine", engine::status);
    route.post("/engine/start", engine::start);
    route.post("/engine/stop", engine::stop);
    route.post("/engine/skip", engine::skip);
    route.get("/history", history::index);

    route.get("/station", station::show);
    route.patch("/station", station::update);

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

    route.get("/djs", djs::index);
    route.post("/djs", djs::store);
    route.patch("/djs/{dj}", djs::update);
    route.delete("/djs/{dj}", djs::destroy);
}

async fn health() -> Json<serde_json::Value> {
    Json(json!({ "status": "ok", "version": env!("CARGO_PKG_VERSION") }))
}
