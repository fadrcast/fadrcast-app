// SPDX-License-Identifier: AGPL-3.0-only
use super::api_error;
use crate::models::Station;
use fadrcast_engine::{Engine, EngineState, EngineStatus};
use laravel::http::NoContent;
use laravel::model::update;
use laravel::prelude::*;

pub async fn status(engine: Inject<dyn Engine>) -> Json<EngineStatus> {
    Json(engine.status().borrow().clone())
}

pub async fn start(engine: Inject<dyn Engine>) -> laravel::Result<Json<EngineStatus>> {
    remember(true).await?;
    if let Err(error) = engine.start().await {
        // Once launched, the engine keeps trying. Otherwise nothing will happen without another request.
        if engine.status().borrow().state == EngineState::Stopped {
            remember(false).await?;
        }
        return Err(api_error(error));
    }
    Ok(status(engine).await)
}

pub async fn stop(engine: Inject<dyn Engine>) -> laravel::Result<Json<EngineStatus>> {
    engine.stop().await.map_err(api_error)?;
    remember(false).await?;
    Ok(status(engine).await)
}

async fn remember(on_air: bool) -> laravel::Result<()> {
    let mut station = Station::current().await?;
    update!(station { on_air }).await
}

pub async fn skip(engine: Inject<dyn Engine>) -> laravel::Result<NoContent> {
    engine.skip().await.map_err(api_error)?;
    Ok(NoContent)
}
