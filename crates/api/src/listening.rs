// SPDX-License-Identifier: AGPL-3.0-only
//! Who is listening right now, and the last few hours.

use crate::audience;
use crate::models::{ListenerSession, Station};
use fadrcast_stats::figures::crowd;
use fadrcast_stats::identity::player;
use serde::Serialize;

/// Seconds shown by the curve, and between two of its points.
const SPAN: i64 = 6 * 3600;
const STEP: i64 = 300;
/// Beyond that, a list says nothing: the total does.
const MOST: usize = 200;
const MOVES: usize = 30;

/// Never holds an address, not even its hash.
#[derive(Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "api.ts"))]
pub struct Live {
    /// Unix time of the server.
    time: i64,
    listeners: usize,
    /// Those who have been there the longest first, 200 at most.
    people: Vec<Listener>,
    /// The last six hours: the most people at the same time in each step of five minutes.
    curve: Vec<Moment>,
    /// Arrivals and departures of these hours, the latest first, 30 at most.
    moves: Vec<Move>,
}

#[derive(Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "api.ts"))]
pub struct Listener {
    /// Of the connection: someone who comes back gets another one.
    id: i64,
    since: i64,
    country: Option<String>,
    /// Name of the application and of the system. Nothing when they are unknown.
    player: Option<String>,
}

#[derive(Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "api.ts"))]
pub struct Moment {
    at: i64,
    listeners: i64,
}

#[derive(Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "api.ts"))]
pub struct Move {
    at: i64,
    /// The same as when this person was listening.
    id: i64,
    /// Seconds spent listening, for a departure. Nothing: an arrival.
    stayed: Option<i64>,
    country: Option<String>,
    player: Option<String>,
}

pub async fn now(station: &Station) -> laravel::Result<Live> {
    let time = audience::now();
    // Whole steps: the curve does not change shape at each answer.
    let from = (time - SPAN).div_euclid(STEP) * STEP;
    let here = || ListenerSession::station_id.eq(station.id) & ListenerSession::is_bot.eq(false);
    // Asked apart: each half has its index, where a sort by arrival would read every listening ever kept.
    let mut sessions =
        ListenerSession::query().filter(here() & ListenerSession::disconnected_at.ge(from)).get().await?;
    sessions.extend(ListenerSession::query().filter(here() & ListenerSession::disconnected_at.is_null()).get().await?);
    sessions.sort_by_key(|session| (session.connected_at, session.id));
    let name = |session: &ListenerSession| session.user_agent.as_deref().and_then(player);

    let open: Vec<_> = sessions.iter().filter(|session| session.disconnected_at.is_none()).collect();
    let person = |session: &&ListenerSession| Listener {
        id: session.id,
        since: session.connected_at,
        country: session.country.clone(),
        player: name(session),
    };

    let bounds: Vec<_> = (from..=time).step_by(STEP as usize).chain([time + 1]).collect();
    let spans: Vec<_> =
        sessions.iter().map(|session| (session.connected_at, session.disconnected_at.unwrap_or(time + 1))).collect();
    let curve = bounds.iter().zip(crowd(&spans, &bounds)).map(|(at, listeners)| Moment { at: *at, listeners });

    let mut moves: Vec<_> = sessions
        .iter()
        .flat_map(|session| {
            let start = session.connected_at;
            let left = session.disconnected_at.map(|end| (end, Some((end - start).max(0))));
            [Some((start, None)), left].into_iter().flatten().map(move |change| (session, change))
        })
        .filter(|(_, (at, _))| *at >= from)
        .collect();
    moves.sort_by_key(|(session, (at, stayed))| std::cmp::Reverse((*at, session.id, stayed.is_some())));
    moves.truncate(MOVES);

    Ok(Live {
        time,
        listeners: open.len(),
        people: open.iter().take(MOST).map(person).collect(),
        curve: curve.collect(),
        moves: moves
            .into_iter()
            .map(|(session, (at, stayed))| Move {
                at,
                id: session.id,
                stayed,
                country: session.country.clone(),
                player: name(session),
            })
            .collect(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use laravel::Application;
    use laravel::model::create;

    #[laravel::test(app = crate::testing::create)]
    async fn people_come_and_go(_app: Application) -> laravel::Result<()> {
        let station = crate::testing::station().await?;
        let time = audience::now();
        let listen = async |start: i64, end: Option<i64>, agent: &str| -> laravel::Result<()> {
            create!(ListenerSession {
                station_id: station.id,
                client_id: 1,
                connected_at: time - start,
                disconnected_at: end.map(|end| time - end),
                last_seen_at: time,
                ip_hash: Some("secret".to_owned()),
                country: Some("FR".to_owned()),
                is_bot: agent == "bot",
                user_agent: Some(agent.to_owned()),
            })
            .await?;
            Ok(())
        };
        listen(9 * 3600, Some(8 * 3600), "VLC/3.0").await?;
        listen(7 * 3600, None, "VLC/3.0").await?;
        listen(3600, Some(1800), "Lavf/60").await?;
        listen(60, None, "unknown").await?;
        listen(60, None, "bot").await?;

        let live = now(&station).await?;
        assert_eq!(live.listeners, 2);
        let players: Vec<_> = live.people.iter().map(|person| person.player.as_deref()).collect();
        assert_eq!(players, [Some("VLC"), None]);
        let moves: Vec<_> = live.moves.iter().map(|change| (time - change.at, change.stayed)).collect();
        assert_eq!(moves, [(60, None), (1800, Some(1800)), (3600, None)]);
        assert_eq!(live.curve.first().map(|moment| moment.listeners), Some(1));
        assert_eq!(live.curve.last().map(|moment| moment.listeners), Some(2));
        assert_eq!(live.curve.iter().filter(|moment| moment.listeners == 0).count(), 0);
        assert!(!serde_json::to_string(&live)?.contains("secret"));
        Ok(())
    }
}
