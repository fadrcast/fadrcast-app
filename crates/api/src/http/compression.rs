// SPDX-License-Identifier: AGPL-3.0-only
//! Text is sent compressed: the interface and its data weigh a third as much.

use axum::http::{Extensions, HeaderMap, StatusCode, Version, header};
use tower_http::compression::CompressionLayer;
use tower_http::compression::predicate::{And, Predicate, SizeAbove};

type Rule = fn(StatusCode, Version, &HeaderMap, &Extensions) -> bool;

/// Below this, there is nothing to gain.
const SMALLEST: u64 = 1024;

pub fn layer() -> CompressionLayer<And<SizeAbove, Rule>> {
    CompressionLayer::new().compress_when(SizeAbove::new(SMALLEST).and(textual as Rule))
}

/// Images, fonts and sound are compressed already. Events must leave as soon as they happen.
fn textual(_: StatusCode, _: Version, headers: &HeaderMap, _: &Extensions) -> bool {
    let kind = headers.get(header::CONTENT_TYPE).and_then(|value| value.to_str().ok()).unwrap_or("");
    !kind.starts_with("text/event-stream")
        && ["text/", "application/json", "image/svg+xml"].iter().any(|prefix| kind.starts_with(prefix))
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::http::HeaderValue;

    #[test]
    fn events_and_sound_leave_as_they_are() {
        let compressed = |kind: &'static str| {
            let headers = HeaderMap::from_iter([(header::CONTENT_TYPE, HeaderValue::from_static(kind))]);
            textual(StatusCode::OK, Version::HTTP_11, &headers, &Extensions::new())
        };
        assert!(compressed("application/json") && compressed("text/javascript; charset=utf-8"));
        assert!(!compressed("text/event-stream") && !compressed("audio/wav") && !compressed("font/woff2"));
    }
}
