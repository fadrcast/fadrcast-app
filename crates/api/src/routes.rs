use crate::http::{engine, now};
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
}

async fn health() -> Json<serde_json::Value> {
    Json(json!({ "status": "ok", "version": env!("CARGO_PKG_VERSION") }))
}
