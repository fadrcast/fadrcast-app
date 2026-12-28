// SPDX-License-Identifier: AGPL-3.0-only
use app::channels::Launcher;
use app::testing::admin;
use async_trait::async_trait;
use fadrcast_core::{Error, Result};
use fadrcast_engine::{Engine, EngineEvent, EngineState, EngineStatus, Program, Stream};
use laravel::http::client::Attachment;
use laravel::testing::prelude::*;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use tokio::sync::{broadcast, watch};

/// Makes the same kind of engine for each station.
struct Fakes {
    failure: Option<fn() -> Error>,
    engines: Mutex<Vec<Arc<FakeEngine>>>,
}

impl Fakes {
    fn swap_into(app: &Application, failure: Option<fn() -> Error>) -> Arc<Self> {
        let fakes = Arc::new(Self { failure, engines: Mutex::default() });
        app.swap_as(fakes.clone() as Arc<dyn Launcher>);
        fakes
    }

    fn engine(&self, index: usize) -> Arc<FakeEngine> {
        self.engines.lock().unwrap()[index].clone()
    }
}

impl Launcher for Fakes {
    fn engine(&self, _: i64, _: PathBuf, _: Arc<dyn Program>) -> Arc<dyn Engine> {
        let engine = Arc::new(FakeEngine {
            failure: self.failure,
            status: watch::Sender::default(),
            events: broadcast::Sender::new(1),
            stream: Mutex::default(),
        });
        self.engines.lock().unwrap().push(engine.clone());
        engine
    }
}

/// An engine that answers what it is told to.
struct FakeEngine {
    failure: Option<fn() -> Error>,
    status: watch::Sender<EngineStatus>,
    events: broadcast::Sender<EngineEvent>,
    /// What it was last asked to broadcast.
    stream: Mutex<Option<Stream>>,
}

impl FakeEngine {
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
    async fn start(&self, stream: Stream) -> Result<()> {
        *self.stream.lock().unwrap() = Some(stream);
        self.go(EngineState::Running)
    }
    async fn stop(&self) -> Result<()> {
        self.go(EngineState::Stopped)
    }
    async fn skip(&self) -> Result<()> {
        self.go(self.status.borrow().state)
    }
    fn cut(&self, _: i64) {}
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
    let fakes = Fakes::swap_into(&app, None);
    app.get("/api/stations/1/engine")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_json(json!({ "state": "stopped", "message": null, "silent": false }));
    // Never started: silence is what is expected.
    app.get("/health/stream").await.assert_ok().assert_json(json!({ "status": "stopped" }));
    app.post("/api/stations/1/engine/start")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_json(json!({ "state": "running" }));
    app.get("/api/stations/1/now").acting_as(&admin).await.assert_ok().assert_json(json!({
        "station": { "name": "Test radio", "mount": "/stream/test-radio" },
        "engine": { "state": "running" },
        "on_air": null,
        "next": null,
        "stream_url": "http://127.0.0.1:8000/stream/test-radio",
        "listeners": 0,
    }));
    app.get("/health/stream").await.assert_ok().assert_json(json!({ "status": "on_air" }));
    let engine = fakes.engine(0);
    engine.status.send_modify(|status| status.silent = true);
    app.get("/health/stream").await.assert_status(503).assert_json(json!({ "status": "silent" }));
    engine.status.send_modify(|status| status.state = EngineState::Error);
    app.get("/health/stream").await.assert_status(503).assert_json(json!({ "status": "down" }));
    app.post("/api/stations/1/engine/stop")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_json(json!({ "state": "stopped" }));
    app.get("/health/stream").await.assert_ok().assert_json(json!({ "status": "stopped" }));
    Ok(())
}

#[laravel::test(app = app::testing::create)]
async fn a_second_command_at_the_same_time_is_refused(app: Application) -> laravel::Result<()> {
    let admin = admin().await?;
    Fakes::swap_into(&app, Some(|| Error::Busy));
    app.post("/api/stations/1/engine/start")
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
    Fakes::swap_into(&app, Some(|| Error::Engine("Icecast does not answer".into())));
    app.post("/api/stations/1/engine/start")
        .acting_as(&admin)
        .header("accept", "application/json")
        .await
        .assert_status(503)
        .assert_json(json!({ "message": "Icecast does not answer" }));
    // Nothing was launched: a restart of the server must not launch it either.
    app.get("/health/stream").await.assert_ok().assert_json(json!({ "status": "stopped" }));
    Ok(())
}

fn small_server() -> Application {
    app::testing::configure().with_envs([("STATIONS_ON_AIR", "2")]).create()
}

#[laravel::test(app = small_server)]
async fn stations_go_on_air_separately_up_to_what_the_server_carries(app: Application) -> laravel::Result<()> {
    let admin = admin().await?;
    let fakes = Fakes::swap_into(&app, None);
    let post = async |path: &str| {
        let new = json!({ "name": "Rock", "timezone": "UTC" });
        app.post(path).acting_as(&admin).header("accept", "application/json").json(new).await
    };
    for id in [2, 3] {
        post("/api/teams/1/stations").await.assert_status(201).assert_json(json!({ "id": id }));
    }
    post("/api/stations/1/engine/start").await.assert_ok();
    post("/api/stations/2/engine/start").await.assert_ok();
    post("/api/stations/2/engine/start").await.assert_ok();
    let refused = post("/api/stations/3/engine/start").await;
    refused.assert_status(409).assert_see("this server is set to carry no more");
    app.get("/api/stations/3/now").acting_as(&admin).await.assert_json(json!({ "engine": { "state": "stopped" } }));

    // One in trouble says so without a word about the other. Engines come in the order they were asked for.
    fakes.engine(0).status.send_modify(|status| status.state = EngineState::Error);
    app.get("/health/stream").await.assert_status(503).assert_json(json!({ "status": "down" }));
    app.get("/health/stream/1").await.assert_ok().assert_json(json!({ "status": "on_air" }));
    app.get("/health/stream/2").await.assert_status(503);
    app.get("/health/stream/3").await.assert_ok().assert_json(json!({ "status": "stopped" }));

    // The one that is deleted leaves its place.
    app.delete("/api/stations/2").acting_as(&admin).await.assert_status(204);
    post("/api/stations/3/engine/start").await.assert_ok();
    app.get("/health/stream").await.assert_ok();
    Ok(())
}

fn with_public_addresses() -> Application {
    let addresses = [("STREAM_URL", "https://radio.test"), ("APP_URL", "https://app.radio.test")];
    app::testing::configure().with_envs(addresses).create()
}

#[laravel::test(app = with_public_addresses)]
async fn a_stream_describes_its_station_to_directories_when_asked_to(app: Application) -> laravel::Result<()> {
    const STATION: &str = "/api/stations/1";
    const URL: &str = "/api/stations/1/directory";
    let admin = admin().await?;
    let fakes = Fakes::swap_into(&app, None);
    let headers = async || {
        app.post("/api/stations/1/engine/stop").acting_as(&admin).await.assert_ok();
        app.post("/api/stations/1/engine/start").acting_as(&admin).await.assert_ok();
        let stream = fakes.engine(0).stream.lock().unwrap().clone().unwrap();
        let headers: Vec<String> = stream.headers.iter().map(|(name, value)| format!("{name}: {value}")).collect();
        (stream.genre, stream.website, headers)
    };
    let list = |listing: &str| app.put(URL).acting_as(&admin).json(json!({ "listing": listing }));

    app.get(URL)
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_json_path("listing", "off")
        .assert_json_path("public_url", "https://radio.test/stream/test-radio");

    for wrong in [
        json!({ "website": "radio.test" }),
        json!({ "website": "https://radio.test/a\r\nicy-do-not-index: 1" }),
        json!({ "genres": "rock\nicy-logo: x" }),
        json!({ "country": "fr" }),
        json!({ "languages": "français" }),
    ] {
        app.patch(STATION)
            .acting_as(&admin)
            .header("accept", "application/json")
            .json(wrong)
            .await
            .assert_unprocessable();
    }

    let description = json!({
        "website": "https://radio.test",
        "genres": " lofi, chill ,",
        "country": "FR",
        "languages": "FR, en",
    });
    app.patch(STATION)
        .acting_as(&admin)
        .json(description)
        .await
        .assert_ok()
        .assert_json_path("directory.genres", "lofi,chill")
        .assert_json_path("directory.languages", "fr,en");
    // Kept, but not said until the station asks to be listed.
    assert_eq!(headers().await, (String::new(), String::new(), vec![]));

    list("listed").await.assert_ok();
    let (genre, website, said) = headers().await;
    assert_eq!((genre.as_str(), website.as_str()), ("lofi,chill", "https://radio.test"));
    let mut expected = vec![
        "icy-index-metadata: 1",
        "icy-country-code: FR",
        "icy-language-codes: fr,en",
        "icy-main-stream-url: https://radio.test/stream/test-radio",
    ];
    assert_eq!(said, expected, "no image, no logo");

    app.get("/stations/1/logo.jpg").await.assert_not_found();
    let image = Attachment::fake_image("logo.png", 200, 200);
    app.post("/api/stations/1/cover").acting_as(&admin).attach("image", image).await.assert_ok();
    app.get("/stations/1/logo.jpg").await.assert_ok().assert_header("content-type", "image/jpeg");
    expected.insert(3, "icy-logo: https://app.radio.test/stations/1/logo.jpg");
    assert_eq!(headers().await.2, expected);

    // Settings of another kind leave the description alone, and the other way round.
    app.patch(STATION)
        .acting_as(&admin)
        .json(json!({ "name": "Other name" }))
        .await
        .assert_ok()
        .assert_json_path("directory.listing", "listed")
        .assert_json_path("directory.country", "FR");

    list("hidden").await.assert_ok();
    let hidden = vec!["icy-index-metadata: 1".to_owned(), "icy-do-not-index: 1".to_owned()];
    assert_eq!(headers().await, (String::new(), String::new(), hidden));
    Ok(())
}
