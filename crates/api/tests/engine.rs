use app::testing::admin;
use async_trait::async_trait;
use fadrcast_core::{Error, Result};
use fadrcast_engine::{Engine, EngineEvent, EngineState, EngineStatus};
use laravel::testing::prelude::*;
use std::sync::Arc;
use tokio::sync::{broadcast, watch};

/// An engine that answers what it is told to.
struct FakeEngine {
    failure: Option<fn() -> Error>,
    status: watch::Sender<EngineStatus>,
    events: broadcast::Sender<EngineEvent>,
}

impl FakeEngine {
    fn swap_into(app: &Application, failure: Option<fn() -> Error>) {
        let engine = Self { failure, status: watch::Sender::default(), events: broadcast::Sender::new(1) };
        app.swap_as(Arc::new(engine) as Arc<dyn Engine>);
    }

    fn go(&self, state: EngineState) -> Result<()> {
        if let Some(failure) = self.failure {
            return Err(failure());
        }
        self.status.send_modify(|status| status.state = state);
        Ok(())
    }
}

#[async_trait]
impl Engine for FakeEngine {
    async fn start(&self) -> Result<()> {
        self.go(EngineState::Running)
    }
    async fn stop(&self) -> Result<()> {
        self.go(EngineState::Stopped)
    }
    async fn skip(&self) -> Result<()> {
        self.go(self.status.borrow().state)
    }
    fn refresh(&self) {}
    fn status(&self) -> watch::Receiver<EngineStatus> {
        self.status.subscribe()
    }
    fn events(&self) -> broadcast::Receiver<EngineEvent> {
        self.events.subscribe()
    }
}

#[laravel::test(app = app::testing::create)]
async fn the_engine_starts_and_stops(app: Application) -> laravel::Result<()> {
    let admin = admin().await?;
    FakeEngine::swap_into(&app, None);
    app.get("/api/engine")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_json(json!({ "state": "stopped", "message": null }));
    app.post("/api/engine/start").acting_as(&admin).await.assert_ok().assert_json(json!({ "state": "running" }));
    app.get("/api/now").acting_as(&admin).await.assert_ok().assert_json(json!({
        "station": { "name": "Test radio", "mount": "/live" },
        "engine": { "state": "running" },
        "on_air": null,
        "next": null,
        "stream_url": "http://127.0.0.1:8000/live",
        "listeners": 0,
    }));
    app.post("/api/engine/stop").acting_as(&admin).await.assert_ok().assert_json(json!({ "state": "stopped" }));
    Ok(())
}

#[laravel::test(app = app::testing::create)]
async fn a_second_command_at_the_same_time_is_refused(app: Application) -> laravel::Result<()> {
    let admin = admin().await?;
    FakeEngine::swap_into(&app, Some(|| Error::Busy));
    app.post("/api/engine/start")
        .acting_as(&admin)
        .header("accept", "application/json")
        .await
        .assert_status(409)
        .assert_json(json!({ "message": "another operation is in progress" }));
    Ok(())
}

#[laravel::test(app = app::testing::create)]
async fn a_failure_of_the_engine_is_explained(app: Application) -> laravel::Result<()> {
    let admin = admin().await?;
    FakeEngine::swap_into(&app, Some(|| Error::Engine("Icecast does not answer".into())));
    app.post("/api/engine/start")
        .acting_as(&admin)
        .header("accept", "application/json")
        .await
        .assert_status(503)
        .assert_json(json!({ "message": "Icecast does not answer" }));
    Ok(())
}
