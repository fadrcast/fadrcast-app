// SPDX-License-Identifier: AGPL-3.0-only
//! Records who listens, from what Icecast reports. A failure here never disturbs a listener.

use crate::channels::Channels;
use crate::config::{Radio, absolute};
use crate::models::{ListenerSession, Station};
use fadrcast_engine::IcecastClient;
use fadrcast_engine::icecast::{FeedEvent, Listener};
use fadrcast_engine::standby::mount_of;
use fadrcast_stats::country::Countries;
use fadrcast_stats::identity::{IpHasher, is_bot};
use fadrcast_stats::sessions::{OpenSession, compare};
use laravel::db;
use laravel::model::create;
use std::collections::HashSet;
use std::net::IpAddr;
use std::sync::Arc;
use std::time::Duration;

/// How often open sessions are confirmed: the precision of a duration cut by a crash.
const CONFIRM_EVERY: Duration = Duration::from_secs(15);
/// Many people often leave together: the list of listeners is asked for once.
const GATHER: Duration = Duration::from_secs(1);
/// More than Icecast needs to move someone from one mount point to another.
const MOVE: Duration = Duration::from_millis(500);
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
    hasher: IpHasher,
    countries: Option<Countries>,
    channels: Arc<Channels>,
}

pub async fn service(container: laravel::container::Container) -> laravel::Result<Audience> {
    let config = container.config();
    let (app, radio) = (&config.app, config.section::<Radio>());
    let icecast = radio.icecast()?;
    Ok(Audience {
        icecast: IcecastClient::new(&icecast),
        hasher: IpHasher::from_file(&app.storage_path("app/statistics.key"))?,
        // Icecast lets nobody in without an answer: a missing file must not silence the station.
        countries: radio.geoip_database.as_ref().and_then(|file| {
            Countries::open(&absolute(app, file))
                .inspect_err(|error| tracing::error!(%error, "every country may listen until it is back"))
                .ok()
        }),
        channels: container.resolve::<Channels>().await?,
    })
}

tokio::task_local! {
    /// The time it is in a simulation.
    pub static IMAGINED: std::cell::Cell<i64>;
}

/// Unix time.
pub fn now() -> i64 {
    IMAGINED.try_with(std::cell::Cell::get).unwrap_or_else(|_| laravel::now().timestamp().as_second())
}

impl Audience {
    /// Name of the country database, if there is one that can be read.
    pub fn country_source(&self) -> Option<String> {
        self.countries.as_ref().map(|countries| countries.source().to_owned())
    }

    pub fn country(&self, ip: IpAddr) -> Option<String> {
        self.countries.as_ref()?.code(ip)
    }

    /// Cut off those who may no longer listen. When they come back, they are told why.
    pub async fn turn_away(&self, station: &Station) -> fadrcast_core::Result<()> {
        for mount in [&station.mount, &mount_of(&station.mount)] {
            for listener in self.icecast.listeners(mount).await? {
                let country = listener.ip.and_then(|ip| self.country(ip));
                if !station.lets_in(country.as_deref()) {
                    self.icecast.disconnect(mount, listener.id).await?;
                }
            }
        }
        Ok(())
    }

    /// Follow the listeners until Icecast goes away.
    pub async fn follow(&self) -> laravel::Result<()> {
        let mut feed = match self.icecast.feed().await {
            Ok(feed) => feed,
            Err(error) => {
                close_lost().await?;
                return Err(error.into());
            }
        };
        // Whoever left before this point did so while nobody was watching.
        self.synchronize_all(true, true).await?;
        let mut confirm = tokio::time::interval(CONFIRM_EVERY);
        confirm.tick().await;
        // Stations someone came to or left, and when to look at who is there.
        let mut changed = HashSet::new();
        let mut look_at: Option<tokio::time::Instant> = None;
        loop {
            tokio::select! {
                event = feed.next() => match event? {
                    Some(FeedEvent::ListenerAttached { mount, id, ip, user_agent, connected_at }) => {
                        if let Some(station) = Station::listened_at(&mount).await? {
                            self.open(station.id, self.visitor(id, connected_at, ip, user_agent)).await?;
                        }
                    }
                    Some(FeedEvent::ListenersChanged { mount }) => {
                        changed.insert(mount);
                        look_at.get_or_insert_with(|| tokio::time::Instant::now() + GATHER);
                    }
                    Some(FeedEvent::Other) => {}
                    None => return Err(laravel::Error::msg("Icecast closed its event feed")),
                },
                () = tokio::time::sleep_until(look_at.unwrap_or_else(tokio::time::Instant::now)),
                    if look_at.is_some() =>
                {
                    look_at = None;
                    for mount in changed.drain() {
                        if let Some(station) = Station::listened_at(&mount).await? {
                            self.synchronize(&station, false, false).await?;
                        }
                    }
                }
                _ = confirm.tick() => self.synchronize_all(false, true).await?,
            }
        }
    }

    fn visitor(&self, client: u64, connected_at: i64, ip: Option<IpAddr>, user_agent: Option<String>) -> Visitor {
        Visitor {
            client,
            connected_at,
            ip_hash: ip.map(|ip| self.hasher.hash(ip)),
            country: ip.and_then(|ip| self.country(ip)),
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
        self.beat(station_id);
        Ok(())
    }

    fn beat(&self, station_id: i64) {
        if let Some(channel) = self.channels.get(station_id) {
            channel.pulse.beat();
        }
    }

    /// Every station where someone may be listening.
    async fn synchronize_all(&self, after_a_gap: bool, confirm: bool) -> laravel::Result<()> {
        let listened: HashSet<i64> =
            db::query!(
                "SELECT DISTINCT station_id FROM listener_sessions INDEXED BY listener_sessions_open_index
                 WHERE disconnected_at IS NULL"
            )
                .select_as::<(i64,)>()
                .await?
                .into_iter()
                .map(|(id,)| id)
                .collect();
        for station in Station::query().get().await? {
            if station.on_air || listened.contains(&station.id) {
                self.synchronize(&station, after_a_gap, confirm).await?;
            }
        }
        Ok(())
    }

    /// Those of its stream, and those who wait for it to come back.
    async fn listeners(&self, station: &Station) -> fadrcast_core::Result<Vec<Listener>> {
        let mut listeners = self.icecast.listeners(&station.mount).await?;
        for waiting in self.icecast.listeners(&mount_of(&station.mount)).await? {
            // Moved between both questions.
            if listeners.iter().all(|listener| listener.id != waiting.id) {
                listeners.push(waiting);
            }
        }
        Ok(listeners)
    }

    /// Make the open sessions match the listeners Icecast has right now.
    ///
    /// With `confirm`, say that the others were still there. Doing so at each arrival would rewrite every open
    /// session many times a second in a crowd.
    async fn synchronize(&self, station: &Station, after_a_gap: bool, confirm: bool) -> laravel::Result<()> {
        let station_id = station.id;
        let open = open_sessions(station_id, None).await?;
        let mut listeners = self.listeners(station).await?;
        let mut now = now();
        let since = |listener: &Listener, now: i64| (listener.id, now - listener.connected);
        let mut connected: Vec<_> = listeners.iter().map(|listener| since(listener, now)).collect();
        let mut differences = compare(&open, &connected);
        if !differences.gone.is_empty() {
            // For a moment, someone who goes from one stream of the station to the other is on neither.
            tokio::time::sleep(MOVE).await;
            listeners = self.listeners(station).await?;
            now = self::now();
            connected = listeners.iter().map(|listener| since(listener, now)).collect();
            differences = compare(&open, &connected);
        }

        if !differences.gone.is_empty() {
            let gone = &differences.gone;
            db::query!(
                "UPDATE listener_sessions SET end_estimated = {after_a_gap},
                 disconnected_at = CASE WHEN {after_a_gap} THEN last_seen_at ELSE {now} END
                 WHERE id IN ({...gone})"
            )
            .update()
            .await?;
            self.beat(station_id);
        }
        if confirm {
            db::query!(
                "UPDATE listener_sessions SET last_seen_at = {now}
                 WHERE station_id = {station_id} AND disconnected_at IS NULL"
            )
            .update()
            .await?;
        }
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
async fn close_lost() -> laravel::Result<()> {
    let limit = now() - LOST_AFTER;
    db::query!(
        "UPDATE listener_sessions SET disconnected_at = last_seen_at, end_estimated = TRUE
         WHERE disconnected_at IS NULL AND last_seen_at < {limit}"
    )
    .update()
    .await?;
    Ok(())
}
