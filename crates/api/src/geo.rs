// SPDX-License-Identifier: AGPL-3.0-only
//! Countries a station refuses, and what they hear instead of its stream.

use crate::audience::Audience;
use crate::config::Radio;
use crate::models::Station;
use crate::radio::stopping;
use async_trait::async_trait;
use fadrcast_engine::{Doorman, Gate};
use laravel::prelude::*;
use std::net::IpAddr;
use std::path::PathBuf;
use std::sync::Arc;
use tokio::sync::{mpsc, oneshot};

/// Folder of the messages among the files of Icecast.
const FOLDER: &str = "geo";

/// The message of a station, on the disk.
pub fn message(station_id: i64) -> PathBuf {
    let config = laravel::config();
    config.section::<Radio>().icecast_files(&config.app).join(FOLDER).join(format!("{station_id}.mp3"))
}

struct Question {
    mount: String,
    ip: IpAddr,
    answer: oneshot::Sender<Option<String>>,
}

/// The gate runs outside the application, which holds the database: it asks the loop below.
struct Door(mpsc::Sender<Question>);

#[async_trait]
impl Doorman for Door {
    async fn instead(&self, mount: &str, ip: IpAddr) -> Option<String> {
        let (answer, file) = oneshot::channel();
        self.0.send(Question { mount: mount.into(), ip, answer }).await.ok()?;
        file.await.ok()?
    }
}

/// Answer Icecast about each listener, for as long as the server runs. Without a country database, it never asks.
pub async fn check_listeners(audience: Inject<Audience>) -> laravel::Result<()> {
    let config = laravel::config();
    let radio = config.section::<Radio>();
    if radio.geoip_database.is_none() {
        return stopping().await;
    }
    let (door, mut questions) = mpsc::channel(64);
    let _gate = Gate::open(
        &radio.listener_check_bind,
        radio.listener_check_port,
        &radio.icecast_admin_password,
        Arc::new(Door(door)),
    )
    .await?;
    let stopping = stopping();
    tokio::pin!(stopping);
    loop {
        let question = tokio::select! {
            result = &mut stopping => return result,
            Some(question) = questions.recv() => question,
        };
        let file = instead(&audience, &question.mount, question.ip).await.unwrap_or_else(|error| {
            tracing::error!(%error, "a listener was let in without being checked");
            None
        });
        let _ = question.answer.send(file);
    }
}

async fn instead(audience: &Audience, mount: &str, ip: IpAddr) -> laravel::Result<Option<String>> {
    let Some(station) = Station::query().filter(Station::mount.eq(mount)).first().await? else { return Ok(None) };
    let refused = !station.lets_in(audience.country(ip).as_deref());
    Ok(refused.then(|| format!("/{FOLDER}/{}.mp3", station.id)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::GeoMode;
    use laravel::Application;
    use laravel::db::Json;

    #[laravel::test(app = crate::testing::create)]
    async fn a_list_of_countries_is_read_one_way_or_the_other(_app: Application) -> laravel::Result<()> {
        let mut station = crate::testing::station().await?;
        station.geo_countries = Some(Json(vec!["FR".into(), "BE".into()]));
        let answers = |station: &Station| [Some("FR"), Some("US"), None].map(|country| station.lets_in(country));
        assert_eq!(answers(&station), [true, true, true]);
        station.geo_mode = GeoMode::Block;
        assert_eq!(answers(&station), [false, true, true]);
        station.geo_mode = GeoMode::Allow;
        assert_eq!(answers(&station), [true, false, true]);
        Ok(())
    }
}
