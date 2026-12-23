// SPDX-License-Identifier: AGPL-3.0-only
use super::now::Now;
use crate::channels::Channels;
use crate::models::{Member, Station, User};
use laravel::auth::Authenticated;
use laravel::http::sse::EventStream;
use laravel::prelude::*;
use std::time::Duration;

/// Sent even when nothing changes, so that the interface notices a dead connection.
const HEARTBEAT: Duration = Duration::from_secs(20);

/// What `/now` answers, each time it changes.
pub async fn follow(channels: Inject<Channels>, user: Authenticated<User>, station: Station) -> EventStream {
    let channel = channels.of(&station);
    let mut status = channel.engine.status();
    let mut pulse = channel.pulse.subscribe();
    let (station_id, user_id) = (station.id, user.id);
    EventStream::channel(async move |sender| {
        loop {
            // The station may be deleted, or this person leave the team, while the page stays open.
            let Some(station) = Station::find(station_id).await? else { return Ok(()) };
            if Member::of(station.team_id, user_id).await?.is_none() {
                return Ok(());
            }
            sender.send(Json(Now::load(station, &channel).await?)).await?;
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
