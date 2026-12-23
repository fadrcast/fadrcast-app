// SPDX-License-Identifier: AGPL-3.0-only
use super::now::Now;
use crate::radio::Pulse;
use fadrcast_engine::Engine;
use laravel::http::sse::EventStream;
use laravel::prelude::*;
use std::time::Duration;

/// Sent even when nothing changes, so that the interface notices a dead connection.
const HEARTBEAT: Duration = Duration::from_secs(20);

/// What `/now` answers, each time it changes.
pub async fn follow(engine: Inject<dyn Engine>, pulse: Inject<Pulse>) -> EventStream {
    let mut status = engine.status();
    let mut pulse = pulse.subscribe();
    EventStream::channel(async move |sender| {
        loop {
            sender.send(Json(Now::load(&*engine).await?)).await?;
            let _ = tokio::time::timeout(HEARTBEAT, async {
                tokio::select! {
                    _ = status.changed() => {}
                    _ = pulse.changed() => {}
                }
            })
            .await;
            // Several things often change together: tell them once.
            tokio::time::sleep(Duration::from_millis(200)).await;
            status.mark_unchanged();
            pulse.mark_unchanged();
        }
    })
}
