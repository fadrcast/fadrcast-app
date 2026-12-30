// SPDX-License-Identifier: AGPL-3.0-only
use app::testing::{admin, configure};
use laravel::http::client::Attachment;
use laravel::testing::prelude::*;
use serde_json::json;

const RULE: &str = "/api/stations/1/geo";
const MESSAGE: &str = "/api/stations/1/geo/message";

/// Ten frames of silence: MPEG-1 layer III, 128 kb/s, 44.1 kHz.
fn mp3() -> Attachment {
    let mut frame = vec![0; 417];
    frame[..4].copy_from_slice(&[0xFF, 0xFB, 0x90, 0x64]);
    Attachment::from_data(frame.repeat(10), "message.mp3")
}

/// The `.env` of a developer may name one.
fn without_countries() -> Application {
    configure().with_envs([("GEOIP_DATABASE", "null")]).create()
}

#[laravel::test(app = without_countries)]
async fn without_a_country_database_nobody_is_refused(app: Application) -> laravel::Result<()> {
    let admin = admin().await?;
    app.get(RULE)
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_json_path("available", false)
        .assert_json_path("unreadable", false);

    let wrong = Attachment::from_data(&b"not audio at all"[..], "message.mp3");
    app.post(MESSAGE)
        .acting_as(&admin)
        .attach("message", wrong)
        .header("accept", "application/json")
        .await
        .assert_unprocessable();
    app.post(MESSAGE).acting_as(&admin).attach("message", mp3()).await.assert_ok().assert_json_path("message", true);

    let block = json!({ "mode": "block", "countries": ["FR"] });
    app.put(RULE).acting_as(&admin).json(block).await.assert_unprocessable();
    app.put(RULE).acting_as(&admin).json(json!({ "mode": "off", "countries": ["fr"] })).await.assert_unprocessable();
    app.delete(MESSAGE).acting_as(&admin).await.assert_ok().assert_json_path("message", false);
    Ok(())
}

fn with_a_missing_file() -> Application {
    configure().with_envs([("GEOIP_DATABASE", "/nowhere/countries.mmdb")]).create()
}

#[laravel::test(app = with_a_missing_file)]
async fn a_missing_country_database_does_not_stop_the_audience(app: Application) -> laravel::Result<()> {
    let admin = admin().await?;
    app.get(RULE)
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_json_path("available", false)
        .assert_json_path("unreadable", true);
    app.get("/api/stations/1/statistics/live").acting_as(&admin).await.assert_ok();
    Ok(())
}

fn with_countries() -> Application {
    let database = std::env::var("FADRCAST_COUNTRIES").unwrap();
    configure().with_envs([("GEOIP_DATABASE", database.as_str())]).create()
}

/// `FADRCAST_COUNTRIES=storage/app/countries.mmdb cargo test -p fadrcast-api --test geo -- --ignored`
#[laravel::test(app = with_countries)]
#[ignore = "needs a country database"]
async fn a_station_refuses_countries_once_it_can_tell_listeners_why(app: Application) -> laravel::Result<()> {
    let admin = admin().await?;
    let rule = |mode: &str, countries: &[&str]| json!({ "mode": mode, "countries": countries });
    app.put(RULE).acting_as(&admin).json(rule("allow", &["FR"])).await.assert_unprocessable();
    app.post(MESSAGE).acting_as(&admin).attach("message", mp3()).await.assert_ok();
    app.put(RULE).acting_as(&admin).json(rule("allow", &[])).await.assert_unprocessable();
    app.put(RULE)
        .acting_as(&admin)
        .json(rule("allow", &["FR", "BE", "FR"]))
        .await
        .assert_ok()
        .assert_json_path("mode", "allow")
        .assert_json_path("countries", json!(["BE", "FR"]));
    app.delete(MESSAGE).acting_as(&admin).header("accept", "application/json").await.assert_unprocessable();
    app.put(RULE).acting_as(&admin).json(rule("off", &["FR"])).await.assert_ok();
    app.delete(MESSAGE).acting_as(&admin).await.assert_ok();
    Ok(())
}
