// SPDX-License-Identifier: AGPL-3.0-only
//! Keeps each station on air when it is meant to be, and tells someone when it is not.

use crate::audience::now;
use crate::channels::{Channel, Channels};
use crate::config::Radio;
use crate::models::Station;
use fadrcast_engine::{EngineState, EngineStatus};
use laravel::http::client;
use laravel::prelude::*;
use serde::Serialize;
use serde_json::json;
use std::time::Duration;

const EVERY: Duration = Duration::from_secs(5);
/// Fadrcast repairs most problems within a few seconds: only the others deserve a message.
const ALERT_AFTER: i64 = 60;
/// A stream that comes and goes is still broken.
const CALM_AFTER: i64 = 30;

/// Why a station that should be on air is not heard.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Trouble {
    Down { reason: Option<String> },
    Silent,
}

impl Trouble {
    /// `None` when all is well, or when someone stopped the station.
    pub fn of(station: &Station, engine: &EngineStatus) -> Option<Self> {
        match engine.state {
            _ if !station.on_air => None,
            EngineState::Running if engine.silent => Some(Self::Silent),
            EngineState::Running => None,
            _ => Some(Self::Down { reason: engine.message.clone() }),
        }
    }
}

/// Watch a station for as long as it exists.
pub async fn keep_on_air(channels: &Channels, channel: &Channel) {
    let config = laravel::config();
    let webhook = config.section::<Radio>().alert_webhook_url.as_deref();
    let mut ticks = tokio::time::interval(EVERY);
    let mut station = None;
    let mut alarm = Alarm::default();
    // At once when the server starts. Later, leave time to whoever is pressing the button right now.
    let mut stopped_ticks = 2;
    loop {
        ticks.tick().await;
        match Station::find(channel.station_id).await {
            Ok(Some(current)) => station = Some(current),
            Ok(None) => return,
            Err(error) => tracing::error!(%error, "cannot read the station"),
        }
        let Some(station) = &station else { continue };
        let mut status = channel.status();
        if station.on_air && status.state == EngineState::Stopped {
            stopped_ticks += 1;
            // Then every 30 seconds, for instance while a disk of music is missing.
            if stopped_ticks == 3 || stopped_ticks % 6 == 0 {
                if let Err(error) = channels.start(station).await {
                    tracing::error!(station = station.id, %error, "cannot go back on air");
                }
                status = channel.status();
            }
        } else {
            stopped_ticks = 0;
        }
        if !station.on_air {
            alarm = Alarm::default();
            continue;
        }
        let trouble = Trouble::of(station, &status);
        let Some(alert) = alarm.observe(now(), trouble) else { continue };
        let Some(webhook) = webhook else { continue };
        if let Err(error) = send(webhook, station, &alert).await {
            // Neither the address, which is often a secret, nor an endless list of attempts.
            tracing::error!(error = %error.to_string().replace(webhook, "ALERT_WEBHOOK_URL"), "alert not sent");
            alarm.not_told(now());
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
enum Alert {
    Raised(Trouble),
    /// Seconds it lasted.
    Cleared(i64),
}

#[derive(Default)]
struct Alarm {
    since: Option<i64>,
    calm_since: Option<i64>,
    told: bool,
    wait_until: i64,
}

impl Alarm {
    fn observe(&mut self, now: i64, trouble: Option<Trouble>) -> Option<Alert> {
        if let Some(trouble) = trouble {
            self.calm_since = None;
            let since = *self.since.get_or_insert(now);
            if self.told || now - since < ALERT_AFTER || now < self.wait_until {
                return None;
            }
            self.told = true;
            return Some(Alert::Raised(trouble));
        }
        let since = self.since?;
        let calm_since = *self.calm_since.get_or_insert(now);
        if now - calm_since < CALM_AFTER {
            return None;
        }
        let told = std::mem::take(self).told;
        told.then_some(Alert::Cleared(calm_since - since))
    }

    /// The message did not leave: the same outage often explains both.
    fn not_told(&mut self, now: i64) {
        if self.since.is_some() {
            self.told = false;
            self.wait_until = now + ALERT_AFTER;
        }
    }
}

async fn send(webhook: &str, station: &Station, alert: &Alert) -> laravel::Result<()> {
    let name = &station.name;
    let (event, text, reason) = match alert {
        Alert::Raised(Trouble::Silent) => ("silent", format!("{name} : on n’entend plus rien sur le flux."), None),
        Alert::Raised(Trouble::Down { reason }) => {
            let why = reason.as_deref().map(|reason| format!(" ({reason})")).unwrap_or_default();
            ("down", format!("{name} : le flux est coupé{why}. Fadrcast réessaie tout seul."), reason.clone())
        }
        Alert::Cleared(seconds) => {
            let minutes = (seconds / 60).max(1);
            ("back", format!("{name} : de retour à l’antenne après {minutes} min."), None)
        }
    };
    // Slack and Mattermost read `text`, Discord reads `content`; scripts have the rest.
    client::post(webhook)
        .timeout(10.seconds())
        .json(json!({ "event": event, "station": name, "reason": reason, "text": text, "content": text }))
        .await?
        .ensure_successful()?;
    Ok(())
}

/// For a monitoring service: an error when a station that should be on air cannot be heard.
pub async fn health(channels: Inject<Channels>) -> laravel::Result<Response> {
    let states = Station::query().get().await?.into_iter().map(|station| state(&station, &channels));
    // The worst one speaks for all.
    Ok(answer(states.max().unwrap_or(State::Stopped)))
}

/// The same for a single station.
pub async fn station_health(channels: Inject<Channels>, station: Station) -> Response {
    answer(state(&station, &channels))
}

/// From the best to the worst.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
enum State {
    Stopped,
    OnAir,
    Silent,
    Down,
}

fn state(station: &Station, channels: &Channels) -> State {
    match Trouble::of(station, &channels.of(station).status()) {
        Some(Trouble::Down { .. }) => State::Down,
        Some(Trouble::Silent) => State::Silent,
        None if station.on_air => State::OnAir,
        None => State::Stopped,
    }
}

fn answer(state: State) -> Response {
    let status = if state >= State::Silent { 503 } else { 200 };
    Json(json!({ "status": state })).with_status(status).into_response()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_lasting_problem_is_told_and_only_once() {
        let mut alarm = Alarm::default();
        let down = || Some(Trouble::Down { reason: None });
        assert_eq!(alarm.observe(0, None), None);
        assert_eq!(alarm.observe(10, down()), None);
        assert_eq!(alarm.observe(40, None), None, "repaired in 30 seconds");
        assert_eq!(alarm.observe(70, None), None, "nobody knew: nothing to add");

        assert_eq!(alarm.observe(100, down()), None);
        // Back for a moment, but not for good.
        assert_eq!(alarm.observe(130, None), None);
        assert_eq!(alarm.observe(150, down()), None);
        assert_eq!(alarm.observe(165, Some(Trouble::Silent)), Some(Alert::Raised(Trouble::Silent)));
        assert_eq!(alarm.observe(170, down()), None);
        assert_eq!(alarm.observe(400, None), None);
        assert_eq!(alarm.observe(430, None), Some(Alert::Cleared(300)));
        assert_eq!(alarm.observe(435, None), None);
    }

    #[test]
    fn a_message_that_did_not_leave_is_sent_again() {
        let mut alarm = Alarm::default();
        assert_eq!(alarm.observe(0, Some(Trouble::Silent)), None);
        assert!(alarm.observe(60, Some(Trouble::Silent)).is_some());
        alarm.not_told(60);
        assert_eq!(alarm.observe(65, Some(Trouble::Silent)), None);
        assert!(alarm.observe(120, Some(Trouble::Silent)).is_some());
    }

    #[laravel::test(app = crate::testing::create)]
    async fn the_message_suits_chat_services(_app: Application) -> laravel::Result<()> {
        let http = client::fake().with("hooks.example.com/*", 200);
        let station = crate::testing::station().await?;
        let trouble = Trouble::Down { reason: Some("Icecast does not answer".into()) };
        send("https://hooks.example.com/abc", &station, &Alert::Raised(trouble)).await?;
        http.assert_sent(|request| {
            let body: serde_json::Value = request.json().unwrap_or_default();
            body["event"] == "down"
                && body["text"] == body["content"]
                && body["text"].as_str().is_some_and(|text| text.contains("Icecast does not answer"))
        });
        Ok(())
    }
}
