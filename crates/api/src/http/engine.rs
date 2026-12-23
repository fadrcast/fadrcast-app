use super::api_error;
use fadrcast_engine::{Engine, EngineStatus};
use laravel::prelude::*;

pub async fn status(engine: Inject<dyn Engine>) -> Json<EngineStatus> {
    Json(engine.status().borrow().clone())
}

pub async fn start(engine: Inject<dyn Engine>) -> laravel::Result<Json<EngineStatus>> {
    engine.start().await.map_err(api_error)?;
    Ok(status(engine).await)
}

pub async fn stop(engine: Inject<dyn Engine>) -> laravel::Result<Json<EngineStatus>> {
    engine.stop().await.map_err(api_error)?;
    Ok(status(engine).await)
}
