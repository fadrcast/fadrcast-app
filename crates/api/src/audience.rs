// SPDX-License-Identifier: AGPL-3.0-only
//! Records who listens, from what Icecast reports. A failure here never disturbs a listener.

use crate::config::{Radio, absolute};
use crate::models::{ListenerSession, Station};
use crate::radio::Pulse;
use fadrcast_engine::IcecastClient;
use fadrcast_engine::icecast::FeedEvent;
use fadrcast_stats::country::Countries;
use fadrcast_stats::identity::{IpHasher, is_bot};
use fadrcast_stats::sessions::{OpenSession, compare};
use laravel::db;
use laravel::model::create;
use std::net::IpAddr;
use std::sync::Arc;
use std::time::Duration;

/// How often open sessions are confirmed: the precision of a duration cut by a crash.
const CONFIRM_EVERY: Duration = Duration::from_secs(15);
/// Many people often leave together: the list of listeners is asked for once.
const GATHER: Duration = Duration::from_secs(1);
/// Without news of a listener for this long, the listening is over.
const LOST_AFTER: i64 = 60;

/// Everything about a listener that is worth keeping, its address left out.
struct Visitor {
    client: u64,
    connected_at: i64,
    ip_hash: Option<String>,
    country: Option<String>,
    user_agent: Option<String>,
}

pub struct Audience {
    icecast: IcecastClient,
    mount: String,
    hasher: IpHasher,
    countries: Option<Countries>,
    pulse: Arc<Pulse>,
}

pub async fn service(container: laravel::container::Container) -> laravel::Result<Audience> {
    let config = container.config();
    let (app, radio) = (&config.app, config.section::<Radio>());
    let icecast = radio.icecast()?;
    Ok(Audience {
        icecast: IcecastClient::new(&icecast),
        mount: icecast.mount,
        hasher: IpHasher::from_file(&app.storage_path("app/statistics.key"))?,
        countries: match &radio.geoip_database {
            Some(file) => Some(Countries::open(&absolute(app, file))?),
            None => None,
        },
        pulse: container.resolve::<Pulse>().await?,
    })
}

pub fn now() -> i64 {
    laravel::now().timestamp().as_second()
}

impl Audience {
    /// Name of the country database, if there is one.
    pub fn country_source(&self) -> Option<String> {
        self.countries.as_ref().map(|countries| countries.source().to_owned())
    }

    /// Follow the listeners until Icecast goes away.
    pub async fn follow(&self) -> laravel::Result<()> {
        let station = Station::current().await?;
        let mut feed = match self.icecast.feed().await {
            Ok(feed) => feed,
            Err(error) => {
                close_lost(station.id).await?;
                return Err(error.into());
            }
        };
        // Whoever left before this point did so while nobody was watching.
        self.synchronize(station.id, true).await?;
        let mut confirm = tokio::time::interval(CONFIRM_EVERY);
        confirm.tick().await;
        let mut departures: Option<tokio::time::Instant> = None;
        loop {
            tokio::select! {
                event = feed.next() => match event? {
                    Some(FeedEvent::ListenerAttached { mount, id, ip, user_agent, connected_at }) if mount == self.mount => {
                        self.open(station.id, self.visitor(id, connected_at, ip, user_agent)).await?;
                    }
                    Some(FeedEvent::ListenersChanged { mount }) if mount == self.mount => {
                        departures.get_or_insert_with(|| tokio::time::Instant::now() + GATHER);
                    }
                    Some(_) => {}
                    None => return Err(laravel::Error::msg("Icecast closed its event feed")),
                },
                () = tokio::time::sleep_until(departures.unwrap_or_else(tokio::time::Instant::now)),
                    if departures.is_some() =>
                {
                    departures = None;
                    self.synchronize(station.id, false).await?;
                }
                _ = confirm.tick() => self.synchronize(station.id, false).await?,
            }
        }
    }

    fn visitor(&self, client: u64, connected_at: i64, ip: Option<IpAddr>, user_agent: Option<String>) -> Visitor {
        Visitor {
            client,
            connected_at,
            ip_hash: ip.map(|ip| self.hasher.hash(ip)),
            country: ip.and_then(|ip| self.countries.as_ref()?.code(ip)),
            user_agent: user_agent.map(|agent| agent.chars().take(255).collect()),
        }
    }

    async fn open(&self, station_id: i64, visitor: Visitor) -> laravel::Result<()> {
        if open_sessions(station_id, Some(visitor.client))
            .await?
            .iter()
            .any(|session| session.is(visitor.client, visitor.connected_at))
        {
            return Ok(());
        }
        create!(ListenerSession {
            station_id,
            client_id: visitor.client as i64,
            connected_at: visitor.connected_at,
            last_seen_at: now(),
            ip_hash: visitor.ip_hash,
            country: visitor.country,
            is_bot: is_bot(visitor.user_agent.as_deref()),
            user_agent: visitor.user_agent,
        })
        .await?;
        self.pulse.beat();
        Ok(())
    }

    /// Make the open sessions match the listeners Icecast has right now.
    async fn synchronize(&self, station_id: i64, after_a_gap: bool) -> laravel::Result<()> {
        let listeners = self.icecast.listeners(&self.mount).await?;
        let now = now();
        let open = open_sessions(station_id, None).await?;
        let connected: Vec<_> = listeners.iter().map(|listener| (listener.id, now - listener.connected)).collect();
        let differences = compare(&open, &connected);

        if !differences.gone.is_empty() {
            let gone = &differences.gone;
            db::query!(
                "UPDATE listener_sessions SET end_estimated = {after_a_gap},
                 disconnected_at = CASE WHEN {after_a_gap} THEN last_seen_at ELSE {now} END
                 WHERE id IN ({...gone})"
            )
            .update()
            .await?;
            self.pulse.beat();
        }
        db::query!(
            "UPDATE listener_sessions SET last_seen_at = {now}
             WHERE station_id = {station_id} AND disconnected_at IS NULL"
        )
        .update()
        .await?;
        for index in differences.arrived {
            let listener = &listeners[index];
            let visitor = self.visitor(listener.id, connected[index].1, listener.ip, listener.user_agent.clone());
            self.open(station_id, visitor).await?;
        }
        Ok(())
    }
}

/// Everyone listening, or only this client of Icecast.
async fn open_sessions(station_id: i64, client: Option<u64>) -> laravel::Result<Vec<OpenSession>> {
    let mut sessions = ListenerSession::query()
        .filter(ListenerSession::station_id.eq(station_id) & ListenerSession::disconnected_at.is_null());
    if let Some(client) = client {
        sessions = sessions.filter(ListenerSession::client_id.eq(client as i64));
    }
    let sessions = sessions.get().await?;
    Ok(sessions
        .into_iter()
        .map(|session| OpenSession {
            id: session.id,
            client: session.client_id as u64,
            connected_at: session.connected_at,
        })
        .collect())
}

/// Close the sessions nobody confirmed for a while, at the last moment they were seen.
async fn close_lost(station_id: i64) -> laravel::Result<()> {
    let limit = now() - LOST_AFTER;
    db::query!(
        "UPDATE listener_sessions SET disconnected_at = last_seen_at, end_estimated = TRUE
         WHERE station_id = {station_id} AND disconnected_at IS NULL AND last_seen_at < {limit}"
    )
    .update()
    .await?;
    Ok(())
}
