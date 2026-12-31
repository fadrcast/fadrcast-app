// SPDX-License-Identifier: AGPL-3.0-only
//! Each test plays the part of the updater, in a folder of its own.

use super::*;
use crate::testing::{admin, create_with_updater, station};
use fadrcast_updater::Stage;

use laravel::http::client::{HttpFake, response};
use laravel::testing::prelude::*;

/// The next versions, whatever this one is.
fn next(minor: u32) -> Version {
    let Version { major, minor: current, .. } = version();
    Version { major, minor: current + minor, patch: 0 }
}

fn release(minor: u32, section: &str) -> String {
    format!("## {} - 2027-01-01\n### {section}\n- Une chose.\n\n", next(minor))
}

fn published(releases: &[String]) -> HttpFake {
    client::fake().with("updates.test/*", response().body(releases.concat())).with("hooks.test/*", 200)
}

fn alive(problem: Option<&str>) {
    say(ALIVE, &Alive { at: now(), problem: problem.map(str::to_owned) });
}

fn say(name: &str, value: &impl Serialize) {
    fadrcast_updater::write(&laravel::config().section::<Publishing>().updater.join(name), value).unwrap();
}

fn finished(id: i64, outcome: Outcome, reason: Option<Reason>) {
    let (from, to, stage) = (version(), next(1), Stage::Checking);
    let detail = reason.map(|_| "no such image".to_owned());
    let (started_at, finished_at, outcome) = (now(), Some(now()), Some(outcome));
    say(REPORT, &Report { id, from, to, stage, started_at, finished_at, outcome, reason, detail, way_back: None });
}

async fn events(http: &HttpFake, count: usize) -> Vec<String> {
    let mut events = Vec::new();
    for _ in 0..200 {
        let told = http.sent().into_iter().filter(|request| request.url().contains("hooks.test"));
        events = told
            .map(|request| {
                request.json::<serde_json::Value>().unwrap_or_default()["event"].as_str().unwrap_or_default().to_owned()
            })
            .collect();
        if events.len() >= count {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
    events
}

#[laravel::test(app = create_with_updater)]
async fn a_harmless_version_is_announced_then_installed_at_night(app: Application) -> laravel::Result<()> {
    let http = published(&[release(2, "À faire avant"), release(1, "Nouveautés")]);
    let boss = admin().await?;
    let (updates, channels) = (app.resolve::<Updates>().await, app.resolve::<Channels>().await);
    alive(None);
    updates.check().await;

    // Nobody asked for it.
    automate(&updates, &channels, now()).await?;
    assert_eq!(Installation::current().await?.planned_version, None);

    app.patch("/api/updates").acting_as(&boss).json(json!({ "auto_update": true })).await.assert_ok();
    let start = now();
    automate(&updates, &channels, start).await?;
    let planned = Installation::current().await?;
    let at = planned.planned_at.expect("a time");
    // Not the one that asks for something, even if it is the latest.
    assert_eq!(planned.planned_version, Some(next(1).to_string()));
    assert!(at >= start + NOTICE && station().await?.local(at).hour() < 6);
    assert_eq!(events(&http, 1).await, ["update_planned"]);

    // Told once, and nothing before the time.
    automate(&updates, &channels, at - 1).await?;
    assert!(AppUpdate::pending().await?.is_none() && !order_file().exists());

    automate(&updates, &channels, at).await?;
    let update = AppUpdate::pending().await?.expect("under way");
    assert!(update.automatic);
    let order: Order = fadrcast_updater::read(&order_file()).expect("an order");
    assert_eq!((order.id, order.from, order.to), (update.id, version(), next(1)));
    assert_eq!(Installation::current().await?.planned_version, None);

    finished(update.id, Outcome::Done, None);
    settle(now()).await?;
    settle(now()).await?;
    assert_eq!(events(&http, 2).await, ["update_planned", "update_done"]);
    assert!(!order_file().exists());
    let answer = app.get("/api/updates").acting_as(&boss).await;
    answer.assert_ok().assert_json_path("history.0.outcome", "done").assert_json_path("under_way", json!(null));
    Ok(())
}

#[laravel::test(app = create_with_updater)]
async fn a_version_that_needs_someone_waits_for_them(app: Application) -> laravel::Result<()> {
    let http = published(&[release(2, "Nouveautés"), release(1, "À faire avant")]);
    let boss = admin().await?;
    let (updates, channels) = (app.resolve::<Updates>().await, app.resolve::<Channels>().await);
    alive(None);
    updates.check().await;
    switch(true).await?;
    for _ in 0..2 {
        automate(&updates, &channels, now()).await?;
    }
    assert_eq!(Installation::current().await?.planned_version, None);
    assert_eq!(events(&http, 1).await, ["update_blocked"], "told once");

    // The next one is harmless, but goes through this one.
    let install = |version: Version, confirmed: bool| {
        app.post("/api/updates").acting_as(&boss).json(json!({ "version": version, "confirmed": confirmed }))
    };
    install(next(2), false).await.assert_unprocessable().assert_invalid(&["confirmed"]);
    install(next(3), true).await.assert_unprocessable().assert_invalid(&["version"]);
    install(version(), true).await.assert_unprocessable().assert_invalid(&["version"]);
    alive(Some("no compose file"));
    install(next(2), true).await.assert_status(409);
    let answer = app.get("/api/updates").acting_as(&boss).await;
    answer.assert_json_path("ready", false).assert_json_path("problem", "no compose file");
    alive(None);
    install(next(2), true).await.assert_ok().assert_json_path("under_way.version", next(2).to_string());
    install(next(2), true).await.assert_status(409);
    Ok(())
}

#[laravel::test(app = create_with_updater)]
async fn a_version_that_failed_is_not_tried_again_by_itself(app: Application) -> laravel::Result<()> {
    let http = published(&[release(1, "Corrections")]);
    station().await?;
    let (updates, channels) = (app.resolve::<Updates>().await, app.resolve::<Channels>().await);
    alive(None);
    updates.check().await;
    switch(true).await?;
    let update = updates.launch(next(1), true).await?;
    finished(update.id, Outcome::RolledBack, Some(Reason::Silent));
    settle(now()).await?;
    assert_eq!(events(&http, 1).await, ["update_failed"]);
    automate(&updates, &channels, now()).await?;
    assert_eq!(Installation::current().await?.planned_version, None);

    // Nobody takes the order: it does not stay there for a later day.
    updates.launch(next(1), false).await?;
    settle(now() + TAKEN_WITHIN).await?;
    assert!(AppUpdate::pending().await?.is_some());
    settle(now() + TAKEN_WITHIN + 1).await?;
    assert!(AppUpdate::pending().await?.is_none() && !order_file().exists());
    let last = AppUpdate::query().order_by(AppUpdate::id.desc()).first_or_fail().await?;
    assert_eq!((last.outcome.as_deref(), last.reason.as_deref()), (Some("failed"), Some("no_updater")));
    Ok(())
}

#[laravel::test(app = create_with_updater)]
async fn a_live_puts_the_update_off(app: Application) -> laravel::Result<()> {
    let http = published(&[release(1, "Corrections")]);
    let station = station().await?;
    let (updates, channels) = (app.resolve::<Updates>().await, app.resolve::<Channels>().await);
    alive(None);
    updates.check().await;
    switch(true).await?;
    automate(&updates, &channels, now()).await?;
    let at = Installation::current().await?.planned_at.expect("a time");

    // Someone does not want it that night.
    postpone().await?;
    let later = Installation::current().await?.planned_at.expect("a time");
    assert!(later >= at + NOTICE && later <= at + 36 * HOUR);

    // On air, but its engine is off here: not a moment to change anything.
    let id = station.id;
    db::query!("UPDATE stations SET on_air = 1 WHERE id = {id}").update().await?;
    automate(&updates, &channels, later).await?;
    assert!(AppUpdate::pending().await?.is_none());
    let morning = night::end(&station, later);
    automate(&updates, &channels, morning).await?;
    let again = Installation::current().await?.planned_at.expect("a time");
    assert!(again > morning && station.local(again).hour() < 6);
    assert_eq!(events(&http, 2).await, ["update_planned", "update_postponed"]);
    Ok(())
}

#[laravel::test(app = create_with_updater)]
async fn an_answer_that_is_not_a_changelog_changes_nothing(app: Application) -> laravel::Result<()> {
    let updates = app.resolve::<Updates>().await;
    station().await?;
    for (answer, trouble) in [
        (response().status(404), Trouble::NotPublished),
        (response().status(500), Trouble::Unreachable),
        (response().body("<html>Sign in</html>"), Trouble::Unreachable),
    ] {
        let _http = client::fake().with("updates.test/*", answer);
        updates.check().await;
        assert_eq!(updates.known().trouble, Some(trouble));
        assert!(updates.known().newer.is_none());
    }
    Ok(())
}
