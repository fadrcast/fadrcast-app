// SPDX-License-Identifier: AGPL-3.0-only
//! What the administrators of the server are told about its versions, wherever they are.

use crate::changelog::Release;
use crate::config::Radio;
use crate::mail;
use crate::models::{AppUpdate, Station, User};
use laravel::http::client;
use laravel::prelude::*;
use serde_json::json;
use std::fmt::Write;
use std::time::Duration;

pub enum News<'a> {
    Planned {
        release: &'a Release,
        at: i64,
    },
    /// It could not be done that night.
    Postponed {
        version: &'a str,
        at: i64,
    },
    /// It is up to someone.
    Blocked {
        release: &'a Release,
    },
    Over(&'a AppUpdate),
}

struct Message {
    event: &'static str,
    version: String,
    subject: String,
    text: String,
    /// Only by e-mail: too long for a chat.
    more: String,
}

const DAYS: [&str; 7] = ["lundi", "mardi", "mercredi", "jeudi", "vendredi", "samedi", "dimanche"];
const MONTHS: [&str; 12] = [
    "janvier",
    "février",
    "mars",
    "avril",
    "mai",
    "juin",
    "juillet",
    "août",
    "septembre",
    "octobre",
    "novembre",
    "décembre",
];

fn moment(station: &Station, at: i64) -> String {
    let local = station.local(at);
    let day = DAYS[local.weekday().to_monday_zero_offset() as usize];
    let month = MONTHS[local.month() as usize - 1];
    let first = if local.day() == 1 { "er" } else { "" };
    format!("{day} {}{first} {month} vers {} h", local.day(), local.hour())
}

fn why(reason: &str) -> &'static str {
    match reason {
        "no_room" => "il ne reste pas assez de place sur le disque",
        "download" => "la nouvelle version n’a pas pu être téléchargée",
        "backup" => "la base n’a pas pu être sauvegardée",
        "start" => "la nouvelle version ne démarre pas",
        "silent" => "la radio ne s’entendait plus avec la nouvelle version",
        "interrupted" => "elle a été interrompue",
        "no_updater" => "le service de mise à jour ne répond pas",
        "not_newer" => "cette version est déjà installée",
        _ => "les réglages du serveur n’ont pas pu être modifiés",
    }
}

fn write(news: &News, station: &Station) -> Message {
    let page = format!("{}server", mail::home());
    let message = |event, version: String, subject, text, more| Message { event, version, subject, text, more };
    match news {
        News::Planned { release, at } => message(
            "update_planned",
            release.version.to_string(),
            format!("Fadrcast {} sera installée {}", release.version, moment(station, *at)),
            format!(
                "Fadrcast {} sera installée {}. Les auditeurs restent connectés. Pour la repousser ou la refuser : {page}",
                release.version,
                moment(station, *at)
            ),
            contents(release),
        ),
        News::Postponed { version, at } => message(
            "update_postponed",
            (*version).to_owned(),
            format!("La mise à jour {version} est reportée"),
            format!(
                "Fadrcast {version} n’a pas été installée cette nuit : l’antenne n’a pas été libre assez longtemps, ou \
                 le serveur était arrêté. Nouvel essai {}. {page}",
                moment(station, *at)
            ),
            String::new(),
        ),
        News::Blocked { release } => message(
            "update_blocked",
            release.version.to_string(),
            format!("Fadrcast {} attend ton accord", release.version),
            format!(
                "Fadrcast {} est sortie, mais ne s’installe pas toute seule : elle demande une action de ta part, ou \
                 change des choses importantes. À lire puis à lancer ici : {page}",
                release.version
            ),
            contents(release),
        ),
        News::Over(update) => {
            let AppUpdate { from_version: from, to_version: to, .. } = update;
            let why = why(update.reason.as_deref().unwrap_or_default());
            let (event, subject, text) = match update.outcome.as_deref() {
                Some("done") => (
                    "update_done",
                    format!("Fadrcast {to} est installée"),
                    format!("Fadrcast est passée de la version {from} à la version {to}. Tout fonctionne. {page}"),
                ),
                Some("rolled_back") => (
                    "update_failed",
                    format!("La mise à jour {to} a échoué, la radio fonctionne"),
                    format!(
                        "La mise à jour {to} a échoué : {why}. La version {from} et sa base ont été remises en place, \
                         la radio fonctionne. Détail : {page}"
                    ),
                ),
                Some("broken") => (
                    "update_failed",
                    format!("La mise à jour {to} a échoué"),
                    format!(
                        "La mise à jour {to} a échoué : {why}. Il a fallu relancer la radio à la main. Détail : {page}"
                    ),
                ),
                _ => (
                    "update_failed",
                    format!("La mise à jour {to} a échoué, rien n’a changé"),
                    format!("La mise à jour {to} a échoué : {why}. La version {from} est toujours là. Détail : {page}"),
                ),
            };
            message(event, to.clone(), subject, text, String::new())
        }
    }
}

fn contents(release: &Release) -> String {
    let mut text = String::new();
    for section in &release.sections {
        let _ = write!(text, "\n\n{}", section.title);
        for item in &section.items {
            let _ = write!(text, "\n- {item}");
        }
    }
    text
}

/// By e-mail to each administrator, and to whoever hears about the troubles of the stations. The interface says it too.
pub async fn tell(news: News<'_>, station: &Station) -> laravel::Result<()> {
    let Message { event, version, subject, text, more } = write(&news, station);
    tracing::info!(event, version, "{subject}");
    if mail::enabled() {
        for user in User::query().filter(User::is_admin.eq(true)).get().await? {
            mail::send_later(user.email, mail::about_versions(&subject, &format!("{text}{more}")));
        }
    }
    let Some(webhook) = webhook() else { return Ok(()) };
    laravel::task::spawn(async move {
        let message = json!({ "event": event, "version": version, "text": text, "content": text });
        for wait in [0, 30, 300] {
            tokio::time::sleep(Duration::from_secs(wait)).await;
            let sent = client::post(&webhook).timeout(10.seconds()).json(&message).await;
            match sent.and_then(|answer| answer.ensure_successful()) {
                Ok(_) => return,
                // Its address is often a secret.
                Err(error) => {
                    tracing::warn!(error = %error.to_string().replace(&webhook, "ALERT_WEBHOOK_URL"), "news not sent");
                }
            }
        }
    });
    Ok(())
}

pub fn webhook() -> Option<String> {
    laravel::config().section::<Radio>().alert_webhook_url.clone().filter(|url| !url.trim().is_empty())
}
