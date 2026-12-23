// SPDX-License-Identifier: AGPL-3.0-only
use super::api_error;
use crate::channels::Channels;
use crate::models::Station;
use fadrcast_engine::{EngineState, EngineStatus};
use laravel::http::NoContent;
use laravel::model::update;
use laravel::prelude::*;

pub async fn status(channels: Inject<Channels>, station: Station) -> Json<EngineStatus> {
    Json(channels.of(&station).status())
}

pub async fn start(channels: Inject<Channels>, mut station: Station) -> laravel::Result<Json<EngineStatus>> {
    update!(station { on_air: true }).await?;
    let started = channels.start(&station).await;
    let status = channels.of(&station).status();
    if let Err(error) = started {
        // Once launched, the engine keeps trying. Otherwise nothing will happen without another request.
        if status.state == EngineState::Stopped {
            update!(station { on_air: false }).await?;
        }
        return Err(api_error(error));
    }
    Ok(Json(status))
}

pub async fn stop(channels: Inject<Channels>, mut station: Station) -> laravel::Result<Json<EngineStatus>> {
    channels.stop(&station).await.map_err(api_error)?;
    update!(station { on_air: false }).await?;
    Ok(Json(channels.of(&station).status()))
}

pub async fn skip(channels: Inject<Channels>, station: Station) -> laravel::Result<NoContent> {
    channels.of(&station).engine.skip().await.map_err(api_error)?;
    Ok(NoContent)
}
