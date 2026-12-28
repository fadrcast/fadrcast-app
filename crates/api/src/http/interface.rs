// SPDX-License-Identifier: AGPL-3.0-only
//! The web interface, compiled into the binary.

use laravel::embed::Embedded;
use laravel::http::{Request, Response, StatusCode};
use laravel::prelude::*;

/// Built with `npm run build` in `web/`. Empty when that was not done before compiling.
static FILES: Embedded = laravel::embed!("../../web/build");

pub async fn show(request: Request) -> laravel::Result<Response> {
    let path = request.path().trim_start_matches('/');
    // A client looking for an OAuth server must not be given the page of the interface.
    if path == "api" || path.starts_with("api/") || path.starts_with(".well-known/") {
        return Err(laravel::abort_with(404, "Not found."));
    }
    let (path, file) = match FILES.get(path) {
        Some(file) => (path, file),
        // Assets have a name that changes with their content: a missing one is not a page.
        None if path.starts_with("_app/") => return Err(laravel::abort(404)),
        // The interface itself knows which page it is.
        None => match FILES.get("index.html") {
            Some(file) => ("index.html", file),
            None => {
                let message = "The interface is not in this build. Run `npm run build` in web/, then compile again.";
                return Ok(message.with_status(StatusCode::SERVICE_UNAVAILABLE).into_response());
            }
        },
    };
    let cache = if path.starts_with("_app/immutable/") { "public, max-age=31536000, immutable" } else { "no-cache" };
    Ok(file.with_header("content-type", content_type(path)).with_header("cache-control", cache))
}

fn content_type(path: &str) -> &'static str {
    match path.rsplit_once('.').map_or("", |(_, extension)| extension) {
        "html" => "text/html; charset=utf-8",
        "js" => "text/javascript; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "json" | "webmanifest" => "application/json",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "ico" => "image/x-icon",
        "woff2" => "font/woff2",
        "txt" => "text/plain; charset=utf-8",
        _ => "application/octet-stream",
    }
}
