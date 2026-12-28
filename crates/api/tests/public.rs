// SPDX-License-Identifier: AGPL-3.0-only
use app::testing::{create, station};
use laravel::db::{self, values};
use laravel::testing::prelude::*;
use std::time::{SystemTime, UNIX_EPOCH};

fn now() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs() as i64
}

async fn track(id: i64, category: &str) -> laravel::Result<()> {
    db::table("tracks")
        .insert(values! {
            id: id, station_id: 1, path: format!("{id}.mp3"), title: format!("Track {id}"), category: category,
            duration_ms: 200_000, size: 1, modified_at: 1, fingerprint: format!("{id}"), added_at: 1
        })
        .await?;
    Ok(())
}

async fn play(kind: &str, title: &str, started_at: i64, ended_at: Option<i64>) -> laravel::Result<()> {
    let track_id = (kind != "live").then_some(1);
    db::table("plays")
        .insert(values! {
            station_id: 1, track_id: track_id, kind: kind, title: title, path: "secret/x.mp3", started_at: started_at,
            ended_at: ended_at
        })
        .await?;
    Ok(())
}

#[laravel::test(app = create)]
async fn anyone_reads_from_any_site_and_errors_are_json(app: Application) -> laravel::Result<()> {
    station().await?;
    for path in ["now", "history", "schedule"] {
        let path = format!("/api/v1/stations/1/{path}");
        app.get(&path)
            .header("origin", "https://example.org")
            .await
            .assert_ok()
            .assert_header("access-control-allow-origin", "*");
        app.post(&path).await.assert_status(405);
    }
    // The rest of the API stays closed to other sites.
    let session = app.get("/api/session").header("origin", "https://example.org").await;
    assert_eq!(session.assert_ok().header("access-control-allow-origin"), None);

    let unknown = app.get("/api/v1/stations/9/now").await;
    assert!(unknown.assert_not_found().json()["message"].is_string());
    for query in [
        "history?limit=0",
        "history?limit=101",
        "history?from=yesterday",
        "history?limit=ten",
        "schedule?days=8",
        "schedule?from=x",
    ] {
        let answer = app.get(format!("/api/v1/stations/1/{query}")).await;
        assert!(answer.assert_unprocessable().json()["message"].is_string(), "{query}");
    }
    app.get("/api/v1/stations/1/schedule?from=9999-12-31").await.assert_unprocessable();
    Ok(())
}

#[laravel::test(app = create)]
async fn requests_are_limited(app: Application) -> laravel::Result<()> {
    station().await?;
    for _ in 0..120 {
        app.get("/api/v1/stations/1/history").await.assert_ok();
    }
    // Some come back while time goes by, and the three addresses share them.
    for _ in 0..120 {
        if app.get("/api/v1/stations/1/now").await.status() == 429 {
            return Ok(());
        }
    }
    panic!("nobody was refused");
}

#[laravel::test(app = create)]
async fn the_title_on_air_comes_with_the_time_of_the_next_one(app: Application) -> laravel::Result<()> {
    station().await?;
    db::table("stations").update(values! { timezone: "UTC" }).await?;
    let get = async || app.get("/api/v1/stations/1/now").await;
    get().await.assert_ok().assert_json(json!({ "on_air": null, "next_at": null }));

    let iso = |at: i64| {
        let day = at.rem_euclid(86_400);
        format!("T{:02}:{:02}:{:02}+00:00", day / 3600, day / 60 % 60, day % 60)
    };
    let next_at = async || get().await.assert_ok().json()["next_at"].as_str().unwrap_or_default().to_owned();
    track(1, "music").await?;
    let started_at = now();
    play("music", "Sunset", started_at, None).await?;
    get()
        .await
        .assert_json_path("on_air.title", "Sunset")
        .assert_json_path("on_air.kind", "music")
        .assert_json_path("on_air.ended_at", json!(null))
        .assert_dont_see("secret");
    assert!(next_at().await.ends_with(&iso(started_at + 200)));

    // An interruption cuts it two minutes later, if it is on time.
    let cut = started_at / 60 * 60 + 120;
    db::table("interruptions")
        .insert(values! {
            station_id: 1, name: "News", track_id: 1, days: "[0,1,2,3,4,5,6]", starts_at: cut % 86_400 / 60,
            on_time: false
        })
        .await?;
    assert!(next_at().await.ends_with(&iso(started_at + 200)));
    db::table("interruptions").update(values! { on_time: true }).await?;
    assert!(next_at().await.ends_with(&iso(cut)));
    db::table("interruptions").update(values! { active: false }).await?;

    // So does a slot, unless the track was chosen for it.
    db::table("clocks").insert(values! { station_id: 1, name: "Evening" }).await?;
    db::table("slots")
        .insert(values! {
            station_id: 1, clock_id: 1, days: "[0,1,2,3,4,5,6]", starts_at: cut % 86_400 / 60,
            ends_at: (cut + 3600) % 86_400 / 60, on_time: true
        })
        .await?;
    assert!(next_at().await.ends_with(&iso(cut)));
    db::table("plays").update(values! { slot_id: 1 }).await?;
    assert!(next_at().await.ends_with(&iso(started_at + 200)));

    db::table("plays").update(values! { ended_at: now() }).await?;
    // Listeners see the station, not the file.
    db::table("tracks").update(values! { cover: "file" }).await?;
    db::table("stations").update(values! { cover: "logo" }).await?;
    play("filler", "Soon", now(), None).await?;
    let cover = get().await.assert_json_path("on_air.kind", "filler").json()["on_air"]["cover_url"].clone();
    assert!(cover.as_str().unwrap().ends_with("/covers/logo.jpg"), "{cover}");
    db::table("plays").update(values! { ended_at: now() }).await?;
    play("live", "Ada", now(), None).await?;
    get().await.assert_json_path("on_air.kind", "live").assert_json_path("next_at", json!(null));
    Ok(())
}

#[laravel::test(app = create)]
async fn the_history_has_neither_jingles_nor_ads(app: Application) -> laravel::Result<()> {
    station().await?;
    db::table("stations").update(values! { timezone: "Europe/Paris", cover: "abc" }).await?;
    track(1, "music").await?;
    // Monday 5 January 2026 at 10:00 in Paris, then every five minutes.
    let ten = 1_767_603_600;
    for (index, kind) in ["music", "jingle", "ad", "podcast", "live", "music"].into_iter().enumerate() {
        let at = ten + 300 * index as i64;
        play(kind, &format!("{kind} {index}"), at, (index < 5).then_some(at + 300)).await?;
    }
    play("filler", "Soon", ten + 100, Some(ten + 110)).await?;
    let titles = async |query: &str| {
        let answer = app.get(format!("/api/v1/stations/1/history{query}")).await.assert_ok().json();
        let titles = answer["titles"].as_array().unwrap().iter();
        titles.map(|title| title["title"].as_str().unwrap().to_owned()).collect::<Vec<_>>()
    };
    assert_eq!(titles("").await, ["music 5", "live 4", "podcast 3", "music 0"]);
    assert_eq!(titles("?limit=2").await, ["music 5", "live 4"]);
    // The same moment, three ways: the start is included, the end is not.
    for from in ["2026-01-05T10:15:00", "2026-01-05T09:15:00Z", "2026-01-05T10:15:00%2B01:00"] {
        assert_eq!(titles(&format!("?from={from}")).await, ["music 5", "live 4", "podcast 3"], "{from}");
        assert_eq!(titles(&format!("?to={from}")).await, ["music 0"], "{from}");
    }
    assert_eq!(titles("?from=2026-01-05T10:15&to=2026-01-05T10:25&limit=1").await, ["live 4"]);
    assert_eq!(titles("?from=2026-01-05").await.len(), 4);
    assert!(titles("?from=2026-01-06").await.is_empty());
    app.get("/api/v1/stations/1/history?to=2026-01-05T10:01").await.assert_ok().assert_json(json!({ "titles": [{
        "kind": "music",
        "title": "music 0",
        "artist": null,
        "started_at": "2026-01-05T10:00:00+01:00",
        "ended_at": "2026-01-05T10:05:00+01:00",
    }] }));
    let cover = app.get("/api/v1/stations/1/history?limit=1").await.json()["titles"][0]["cover_url"].clone();
    assert!(cover.as_str().unwrap().starts_with("http") && cover.as_str().unwrap().ends_with("/covers/abc.jpg"));
    Ok(())
}

#[laravel::test(app = create)]
async fn the_schedule_lists_programmes_and_what_interrupts_them(app: Application) -> laravel::Result<()> {
    station().await?;
    db::table("stations").update(values! { timezone: "Europe/Paris" }).await?;
    track(1, "podcast").await?;
    for name in ["Usual", "Night", "Morning"] {
        db::table("clocks").insert(values! { station_id: 1, name: name }).await?;
    }
    let slot = async |clock_id: i64, days: &str, starts_at: i64, ends_at: i64, on_time: bool| {
        db::table("slots")
            .insert(values! {
                station_id: 1, clock_id: clock_id, days: days, starts_at: starts_at, ends_at: ends_at, on_time: on_time
            })
            .await
    };
    // From 22:00 to 2:00 every night, and from 7:00 to 9:00 on Monday.
    slot(2, "[0,1,2,3,4,5,6]", 22 * 60, 2 * 60, false).await?;
    slot(3, "[0]", 7 * 60, 9 * 60, true).await?;
    let interruption = async |name: &str, starts_at: i64, every: Option<i64>, until: Option<i64>, active: bool| {
        db::table("interruptions")
            .insert(values! {
                station_id: 1, name: name, days: "[0,1,2,3,4,5,6]", starts_at: starts_at, every: every, until: until,
                active: active, on_time: every.is_none(), track_id: every.is_none().then_some(1), ads: every.is_some()
            })
            .await
    };
    interruption("News", 8 * 60, None, None, true).await?;
    interruption("Ads", 7 * 60 + 30, Some(30), Some(8 * 60 + 30), true).await?;
    interruption("Off", 7 * 60, None, None, false).await?;

    let schedule = async |query: &str| {
        let answer = app.get(format!("/api/v1/stations/1/schedule{query}")).await.assert_ok().json();
        answer["programmes"].as_array().unwrap().clone()
    };
    let hours = |programmes: &[serde_json::Value]| {
        let text = |value: &serde_json::Value| value.as_str().unwrap_or("-").to_owned();
        let line =
            |p: &serde_json::Value| format!("{} {} {}", text(&p["name"]), text(&p["starts_at"]), text(&p["ends_at"]));
        programmes.iter().map(line).collect::<Vec<_>>()
    };
    // Monday 5 January 2026. Without a usual clock, any music plays between the slots.
    let monday = schedule("?from=2026-01-05&days=1").await;
    assert_eq!(
        hours(&monday),
        [
            "Night 2026-01-04T22:00:00+01:00 2026-01-05T02:00:00+01:00",
            "- 2026-01-05T02:00:00+01:00 2026-01-05T07:00:00+01:00",
            "Morning 2026-01-05T07:00:00+01:00 2026-01-05T09:00:00+01:00",
            "- 2026-01-05T09:00:00+01:00 2026-01-05T22:00:00+01:00",
            "Night 2026-01-05T22:00:00+01:00 2026-01-06T02:00:00+01:00",
        ]
    );
    let at = |hour: &str| format!("2026-01-05T{hour}:00+01:00");
    assert_eq!(monday[2]["on_time"], true);
    assert_eq!(
        monday[2]["interruptions"],
        json!([
            { "name": "Ads", "kind": "ad", "at": at("07:30"), "on_time": false },
            { "name": "News", "kind": "podcast", "at": at("08:00"), "on_time": true },
            { "name": "Ads", "kind": "ad", "at": at("08:00"), "on_time": false },
            { "name": "Ads", "kind": "ad", "at": at("08:30"), "on_time": false },
        ])
    );
    assert_eq!(monday[1]["interruptions"], json!([]));
    // The station keeps one to itself.
    db::table("interruptions").filter(db::raw!("name = 'Ads'")).update(values! { public: false }).await?;
    let news = json!([{ "name": "News", "kind": "podcast", "at": at("08:00"), "on_time": true }]);
    assert_eq!(schedule("?from=2026-01-05&days=1").await[2]["interruptions"], news);

    // Sunday 29 March 2026 lasts 23 hours: 2:00 does not exist, the night ends at 3:00 instead.
    db::table("stations").update(values! { clock_id: 1 }).await?;
    assert_eq!(
        hours(&schedule("?from=2026-03-29&days=1").await),
        [
            "Night 2026-03-28T22:00:00+01:00 2026-03-29T03:00:00+02:00",
            "Usual 2026-03-29T03:00:00+02:00 2026-03-29T22:00:00+02:00",
            "Night 2026-03-29T22:00:00+02:00 2026-03-30T02:00:00+02:00",
        ]
    );
    // Without parameters, a week from today.
    assert!(schedule("").await.len() >= 15);
    Ok(())
}
