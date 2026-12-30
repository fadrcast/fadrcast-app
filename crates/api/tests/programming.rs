// SPDX-License-Identifier: AGPL-3.0-only
use app::testing::{admin, create, editor, music_folder};
use laravel::db::{self, values};
use laravel::http::client::Attachment;
use laravel::testing::prelude::*;

async fn tracks(titles: &[&str]) -> laravel::Result<()> {
    for title in titles {
        db::table("tracks")
            .insert(values! {
                station_id: 1, path: format!("{title}.mp3"), title: *title, duration_ms: 60_000, size: 1, modified_at: 1,
                fingerprint: *title, added_at: 1
            })
            .await?;
    }
    Ok(())
}

#[laravel::test(app = create)]
async fn tracks_are_listed_searched_and_corrected(app: Application) -> laravel::Result<()> {
    let admin = admin().await?;
    tracks(&["Sunset", "Rain 100%", "Rain"]).await?;
    app.get("/api/stations/1/tracks").acting_as(&admin).await.assert_ok().assert_json_count_at("data", 3);
    app.get("/api/stations/1/tracks?search=100%25").acting_as(&admin).await.assert_ok().assert_json_count_at("data", 1);
    app.get("/api/stations/1/tracks?state=missing").acting_as(&admin).await.assert_ok().assert_json_count_at("data", 0);
    app.get("/api/stations/1/tracks?sort=title&descending=true")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_json_path("data.0.title", "Sunset");
    app.patch("/api/stations/1/tracks/1")
        .acting_as(&admin)
        .json(json!({ "artist": "Kalizo" }))
        .await
        .assert_ok()
        .assert_json(json!({ "title": "Sunset", "artist": "Kalizo", "edited": true }));
    app.patch("/api/stations/1/tracks/1")
        .acting_as(&admin)
        .json(json!({ "title": "" }))
        .await
        .assert_unprocessable()
        .assert_invalid(&["title"]);
    app.delete("/api/stations/1/tracks/1").acting_as(&admin).await.assert_status(204);
    app.get("/api/stations/1/tracks/1").acting_as(&admin).await.assert_not_found();
    Ok(())
}

#[laravel::test(app = create)]
async fn files_are_deleted_from_the_folder(app: Application) -> laravel::Result<()> {
    let editor = editor().await?;
    // Names of this test alone: the music folder is a real one.
    let names = ["delete-a", "delete-b", "delete-c"];
    tracks(&names).await?;
    let media = music_folder().await?;
    std::fs::create_dir_all(&media)?;
    let file = |name: &str| media.join(format!("{name}.mp3"));
    // The last one is already gone.
    for name in &names[..2] {
        std::fs::write(file(name), b"sound")?;
    }
    app.post("/api/stations/1/playlists").acting_as(&editor).json(json!({ "name": "Night" })).await.assert_status(201);
    let fill = json!({ "track_ids": [1, 2] });
    app.put("/api/stations/1/playlists/1/tracks").acting_as(&editor).json(fill).await.assert_ok();

    let all = json!({ "track_ids": [2, 3] });
    app.post("/api/stations/1/library/usage")
        .acting_as(&editor)
        .json(all.clone())
        .await
        .assert_ok()
        .assert_exact_json(json!({ "playlists": ["Night"], "interruptions": [] }));
    let outside = json!({ "track_ids": [9] });
    app.delete("/api/stations/1/library/files").acting_as(&editor).json(outside).await.assert_unprocessable();
    app.delete("/api/stations/1/library/files").acting_as(&editor).json(all).await.assert_status(204);
    assert!(file("delete-a").is_file() && !file("delete-b").exists());
    app.get("/api/stations/1/tracks").acting_as(&editor).await.assert_json_count_at("data", 1);
    app.get("/api/stations/1/playlists/1").acting_as(&editor).await.assert_json_count_at("tracks", 1);

    app.delete("/api/stations/1/tracks/1").acting_as(&editor).await.assert_status(204);
    assert!(!file("delete-a").exists());
    Ok(())
}

#[laravel::test(app = create)]
async fn a_playlist_is_filled_and_reordered(app: Application) -> laravel::Result<()> {
    let admin = admin().await?;
    tracks(&["a", "b", "c"]).await?;
    app.post("/api/stations/1/playlists")
        .acting_as(&admin)
        .json(json!({ "name": "Night" }))
        .await
        .assert_status(201)
        .assert_json(json!({ "id": 1, "name": "Night" }));
    app.post("/api/stations/1/playlists")
        .acting_as(&admin)
        .json(json!({ "name": "Night" }))
        .await
        .assert_invalid(&["name"]);
    app.patch("/api/stations/1/playlists/1").acting_as(&admin).json(json!({ "name": "Night" })).await.assert_ok();
    app.put("/api/stations/1/playlists/1/tracks")
        .acting_as(&admin)
        .json(json!({ "track_ids": [3, 1] }))
        .await
        .assert_ok()
        .assert_json_path("tracks.0.title", "c")
        .assert_json_path("tracks.1.title", "a");
    app.post("/api/stations/1/playlists/1/tracks")
        .acting_as(&admin)
        .json(json!({ "track_ids": [1, 2] }))
        .await
        .assert_ok()
        .assert_json_count_at("tracks", 3)
        .assert_json_path("tracks.2.title", "b");
    // A clock was at the last track, b: it goes on from there wherever b goes.
    db::table("clocks").insert(values! { station_id: 1, name: "Day" }).await?;
    db::table("clock_cursors").insert(values! { clock_id: 1, playlist_id: 1, position: 2 }).await?;
    app.put("/api/stations/1/playlists/1/tracks")
        .acting_as(&admin)
        .json(json!({ "track_ids": [2, 3, 1] }))
        .await
        .assert_ok();
    assert_eq!(db::table("clock_cursors").value::<i64>("position").await?, Some(0));
    for wrong in [json!([1, 1]), json!([9])] {
        app.put("/api/stations/1/playlists/1/tracks")
            .acting_as(&admin)
            .json(json!({ "track_ids": wrong }))
            .await
            .assert_unprocessable()
            .assert_invalid(&["track_ids"]);
    }
    app.get("/api/stations/1/playlists")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_json_path("0.tracks_count", 3)
        .assert_json_path("0.duration_ms", 180_000);
    app.get("/api/stations/1/tracks?outside=1").acting_as(&admin).await.assert_json_count_at("data", 0);
    app.delete("/api/stations/1/playlists/1").acting_as(&admin).await.assert_status(204);
    assert_eq!(db::table("playlist_tracks").count().await?, 0);
    Ok(())
}

#[laravel::test(app = create)]
async fn a_file_belongs_to_one_category(app: Application) -> laravel::Result<()> {
    let editor = editor().await?;
    tracks(&["a", "b", "c"]).await?;
    let create = json!({ "name": "Night" });
    app.post("/api/stations/1/playlists").acting_as(&editor).json(create).await.assert_status(201);
    let create = json!({ "name": "Waits", "category": "filler" });
    app.post("/api/stations/1/playlists").acting_as(&editor).json(create).await.assert_invalid(&["category"]);
    let create = json!({ "name": "Shops", "category": "ad" });
    app.post("/api/stations/1/playlists").acting_as(&editor).json(create).await.assert_status(201);
    let fill = json!({ "track_ids": [1, 2, 3] });
    app.put("/api/stations/1/playlists/2/tracks")
        .acting_as(&editor)
        .json(fill.clone())
        .await
        .assert_invalid(&["track_ids"]);
    app.put("/api/stations/1/playlists/1/tracks").acting_as(&editor).json(fill).await.assert_ok();

    let sort = |category: &str, ids: &[i64]| {
        let body = json!({ "category": category, "track_ids": ids });
        app.put("/api/stations/1/library/categories").acting_as(&editor).json(body)
    };
    sort("ad", &[1, 2]).await.assert_ok().assert_exact_json(json!({ "playlists": ["Night"] }));
    sort("news", &[1]).await.assert_invalid(&["category"]);
    sort("ad", &[9]).await.assert_unprocessable();
    app.get("/api/stations/1/library/categories")
        .acting_as(&editor)
        .await
        .assert_exact_json(json!({ "music": 1, "jingle": 0, "podcast": 0, "ad": 2, "filler": 0 }));
    app.get("/api/stations/1/playlists/1").acting_as(&editor).await.assert_json_count_at("tracks", 1);
    app.get("/api/stations/1/tracks?category=music").acting_as(&editor).await.assert_json_count_at("data", 1);
    app.get("/api/stations/1/tracks?category=ad&search=a").acting_as(&editor).await.assert_json_count_at("data", 1);
    Ok(())
}

#[laravel::test(app = create)]
async fn a_podcast_has_a_first_and_a_last_day(app: Application) -> laravel::Result<()> {
    let editor = editor().await?;
    tracks(&["talk"]).await?;
    db::query!("UPDATE tracks SET category = 'podcast'").update().await?;
    let set = |periods: serde_json::Value| {
        app.put("/api/stations/1/tracks/1/periods").acting_as(&editor).json(json!({ "periods": periods }))
    };
    let day = json!({ "starts_on": "2026-01-01", "ends_on": "2026-01-31", "days": [], "hours": [] });
    set(json!([day])).await.assert_ok().assert_json(json!({ "periods": [day] }));
    set(json!([day, day])).await.assert_invalid(&["periods"]);
    set(json!([{ "days": [1] }])).await.assert_invalid(&["periods"]);
    set(json!([{ "hours": [{ "starts_at": 0, "ends_at": 60 }] }])).await.assert_invalid(&["periods"]);
    let url = "/api/stations/1/tracks?category=podcast&state=over";
    app.get(url).acting_as(&editor).await.assert_ok().assert_json_count_at("data", 1);
    set(json!([])).await.assert_ok().assert_json(json!({ "periods": [] }));
    Ok(())
}

#[laravel::test(app = create)]
async fn an_ad_has_periods(app: Application) -> laravel::Result<()> {
    let editor = editor().await?;
    tracks(&["a", "b", "c"]).await?;
    let set = |id: i64, periods: serde_json::Value| {
        let body = json!({ "periods": periods });
        app.put(format!("/api/stations/1/tracks/{id}/periods")).acting_as(&editor).json(body)
    };
    set(1, json!([])).await.assert_invalid(&["periods"]);
    db::table("tracks").update(values! { category: "ad" }).await?;

    set(1, json!([{ "starts_on": "2026-02-01", "ends_on": "2026-01-01" }])).await.assert_invalid(&["periods"]);
    set(1, json!([{ "days": [7] }])).await.assert_invalid(&["periods"]);
    set(1, json!([{ "starts_on": "2026-02-30" }])).await.assert_unprocessable();
    set(1, json!([{ "hours": [{ "starts_at": 1440, "ends_at": 10 }] }])).await.assert_unprocessable();
    let hours = json!([{ "starts_at": 420, "ends_at": 540 }]);
    let past = json!({ "starts_on": "2020-01-01", "ends_on": "2020-01-31", "days": [0], "hours": hours });
    set(1, json!([past])).await.assert_ok().assert_json(json!({ "periods": [past], "edited": false }));
    set(2, json!([{ "starts_on": "2120-01-01" }, past])).await.assert_ok();
    for (state, title) in [("over", "a"), ("upcoming", "b"), ("current", "c")] {
        let found = app.get(format!("/api/stations/1/tracks?state={state}")).acting_as(&editor).await;
        found.assert_json_count_at("data", 1).assert_json_path("data.0.title", title);
    }
    set(1, json!([past, { "starts_on": "2020-01-01" }])).await.assert_ok();
    let found = app.get("/api/stations/1/tracks?state=current").acting_as(&editor).await;
    found.assert_json_count_at("data", 2);
    Ok(())
}

#[laravel::test(app = create)]
async fn the_points_of_a_track_are_chosen(app: Application) -> laravel::Result<()> {
    let editor = editor().await?;
    tracks(&["a"]).await?;
    db::table("tracks").update(values! { points: r#"{"end":58000}"#, points_found: r#"{"end":58000}"# }).await?;
    let set = |points| app.put("/api/stations/1/tracks/1/points").acting_as(&editor).json(points);
    set(json!({ "start": 1000, "next": 50_000 })).await.assert_ok().assert_json(json!({
        "points": { "start": 1000, "intro": null, "next": 50_000, "end": 58_000 },
        "points_by_hand": ["start", "next"],
    }));
    let none = json!({ "points": { "start": null, "intro": null, "next": null, "end": null } });
    set(json!({ "end": null })).await.assert_ok().assert_json(none);
    // The suggestion gives way to a choice it does not go with.
    set(json!({ "start": 59_000 })).await.assert_ok().assert_json(json!({ "points": { "end": null } }));
    for wrong in [
        json!({ "start": -1 }),
        json!({ "end": 60_001 }),
        json!({ "start": 20_000, "end": 10_000 }),
        json!({ "next": 10_000 }),
        json!({ "intro": 59_000 }),
    ] {
        set(wrong).await.assert_invalid(&["points"]);
    }
    set(json!({})).await.assert_ok().assert_json(json!({ "points": { "end": 58_000 }, "points_by_hand": [] }));
    for sound in ["waveform", "excerpt?from=0&length=1000"] {
        let answer = app.get(format!("/api/stations/1/tracks/1/{sound}")).acting_as(&editor).await;
        answer.assert_status(409);
    }
    Ok(())
}

#[laravel::test(app = create)]
async fn a_file_is_heard_in_parts(app: Application) -> laravel::Result<()> {
    let admin = admin().await?;
    tracks(&["a"]).await?;
    let get = |path: &'static str| app.get(format!("/api/stations/1{path}")).acting_as(&admin);
    get("/tracks/1/file").await.assert_status(409);
    let media = get("").await.json()["media"].as_str().unwrap().to_owned();
    std::fs::write(format!("{media}/a.mp3"), "0123456789")?;
    get("/tracks/1/file").await.assert_ok().assert_header("accept-ranges", "bytes").assert_see("0123456789");
    let part = get("/tracks/1/file").header("range", "bytes=2-4").await;
    part.assert_status(206).assert_header("content-range", "bytes 2-4/10").assert_see("234").assert_dont_see("5");
    Ok(())
}

#[laravel::test(app = create)]
async fn the_cover_on_air_has_a_public_address(app: Application) -> laravel::Result<()> {
    let admin = admin().await?;
    tracks(&["a"]).await?;
    let cover = async || app.get("/stations/1/cover").await;
    cover().await.assert_not_found();

    let image = |side| Attachment::fake_image("cover.png", side, side);
    app.post("/api/stations/1/cover").acting_as(&admin).attach("image", image(200)).await.assert_ok();
    let usual = cover().await.assert_status(302).header("location").unwrap().to_owned();
    app.get(&usual).await.assert_ok().assert_header("content-type", "image/jpeg");

    db::table("plays")
        .insert(values! { station_id: 1, track_id: 1, kind: "music", title: "a", path: "a.mp3", started_at: 1 })
        .await?;
    assert_eq!(cover().await.header("location"), Some(usual.as_str()), "a track without one shows that of the station");
    let wrong = Attachment::fake("cover.png", 3);
    app.post("/api/stations/1/tracks/1/cover")
        .acting_as(&admin)
        .attach("image", wrong)
        .await
        .assert_invalid(&["image"]);
    app.post("/api/stations/1/tracks/1/cover").acting_as(&admin).attach("image", image(300)).await.assert_ok();
    assert_ne!(cover().await.header("location"), Some(usual.as_str()));
    app.delete("/api/stations/1/tracks/1/cover").acting_as(&admin).await.assert_json(json!({ "cover": null }));
    assert_eq!(cover().await.header("location"), Some(usual.as_str()));

    app.get("/covers/..%2F..%2F.env").await.assert_not_found();
    app.get(format!("/covers/{}.jpg", "0".repeat(64))).await.assert_not_found();
    Ok(())
}

#[laravel::test(app = create)]
async fn a_clock_is_made_of_steps(app: Application) -> laravel::Result<()> {
    let editor = editor().await?;
    tracks(&["a", "b"]).await?;
    db::table("tracks").filter(db::raw!("id = 2")).update(values! { points: r#"{"start":10000,"end":30000}"# }).await?;
    for (name, tracks) in [("Songs", json!([1, 2])), ("Nothing", json!([]))] {
        app.post("/api/stations/1/playlists").acting_as(&editor).json(json!({ "name": name })).await.assert_status(201);
        let path = format!("/api/stations/1/playlists/{}/tracks", if name == "Songs" { 1 } else { 2 });
        app.put(path).acting_as(&editor).json(json!({ "track_ids": tracks })).await.assert_ok();
    }
    app.get("/api/stations/1/library/variety").acting_as(&editor).await.assert_ok().assert_json(json!([
        { "playlist_id": null, "titles": 2, "artists": 2, "average_ms": 40_000 },
        { "playlist_id": 1, "titles": 2, "artists": 2, "average_ms": 40_000 },
    ]));
    let step = |playlist, count| json!({ "playlist_id": playlist, "count": count });
    let day = json!({ "name": "Day", "color": 2, "steps": [step(1, 3), step(2, 1)] });
    app.post("/api/stations/1/clocks").acting_as(&editor).json(day.clone()).await.assert_status(201).assert_json(
        json!({
            "duration_ms": 120_000,
            "steps": [
                { "playlist": "Songs", "count": 3, "mode": "shuffle", "average_ms": 40_000 },
                { "playlist": "Nothing", "count": 1, "average_ms": null },
            ],
        }),
    );
    app.post("/api/stations/1/clocks").acting_as(&editor).json(day).await.assert_invalid(&["name"]);
    for (field, steps, color) in [
        ("steps.0.count", json!([step(1, 0)]), 1),
        ("steps.1.playlist_id", json!([step(1, 1), step(9, 1)]), 1),
        ("color", json!([]), 9),
    ] {
        let body = json!({ "name": "Day", "color": color, "steps": steps });
        app.put("/api/stations/1/clocks/1").acting_as(&editor).json(body).await.assert_invalid(&[field]);
    }
    let turned = json!({ "name": "Day", "color": 2, "steps": [step(2, 1), step(1, 1)] });
    app.put("/api/stations/1/clocks/1")
        .acting_as(&editor)
        .json(turned)
        .await
        .assert_ok()
        .assert_json_path("steps.1.playlist", "Songs");
    // Steps go with their playlist.
    app.delete("/api/stations/1/playlists/2").acting_as(&editor).await.assert_status(204);
    app.get("/api/stations/1/clocks").acting_as(&editor).await.assert_json_count_at("0.steps", 1);
    app.delete("/api/stations/1/clocks/1").acting_as(&editor).await.assert_status(204);
    app.get("/api/stations/1/clocks").acting_as(&editor).await.assert_json_count(0);
    Ok(())
}

#[laravel::test(app = create)]
async fn slots_never_overlap(app: Application) -> laravel::Result<()> {
    let admin = admin().await?;
    app.post("/api/stations/1/clocks")
        .acting_as(&admin)
        .json(json!({ "name": "Night", "color": 3 }))
        .await
        .assert_status(201);
    let slot = |days: &[u8], starts_at: u32, ends_at: u32| json!({ "clock_id": 1, "days": days, "starts_at": starts_at, "ends_at": ends_at });
    app.post("/api/stations/1/slots")
        .acting_as(&admin)
        .json(slot(&[6], 1320, 120))
        .await
        .assert_status(201)
        .assert_json(json!({ "days": [6] }));
    app.post("/api/stations/1/slots")
        .acting_as(&admin)
        .json(slot(&[0], 60, 180))
        .await
        .assert_unprocessable()
        .assert_invalid(&["starts_at"]);
    app.post("/api/stations/1/slots").acting_as(&admin).json(slot(&[0], 120, 180)).await.assert_status(201);
    app.put("/api/stations/1/slots/2").acting_as(&admin).json(slot(&[0], 120, 240)).await.assert_ok();
    app.put("/api/stations/1/slots/2").acting_as(&admin).json(slot(&[0], 100, 240)).await.assert_unprocessable();
    app.post("/api/stations/1/slots").acting_as(&admin).json(slot(&[7], 0, 10)).await.assert_invalid(&["days"]);
    app.post("/api/stations/1/slots").acting_as(&admin).json(slot(&[1], 1440, 10)).await.assert_invalid(&["starts_at"]);
    app.delete("/api/stations/1/slots/1").acting_as(&admin).await.assert_status(204);
    app.get("/api/stations/1/slots").acting_as(&admin).await.assert_json_count(1);
    Ok(())
}

#[laravel::test(app = create)]
async fn an_interruption_plays_a_file_or_a_playlist(app: Application) -> laravel::Result<()> {
    let admin = admin().await?;
    tracks(&["ad", "intro"]).await?;
    app.post("/api/stations/1/playlists").acting_as(&admin).json(json!({ "name": "Ads" })).await.assert_status(201);
    let post = |path: &'static str, body: serde_json::Value| {
        app.post(format!("/api/stations/1/interruptions{path}")).acting_as(&admin).json(body)
    };
    let news = json!({ "name": "News", "days": [0, 2], "starts_at": 480, "track_id": 1, "intro_id": 2, "bed_id": 2 });
    post("", news.clone()).await.assert_status(201).assert_json(json!({
        "name": "News", "active": true, "public": true, "on_time": true, "count": 1, "mode": "shuffle", "position": 0,
        "source": "ad", "intro": "intro", "outro": null, "bed": "intro", "bed_below": 18, "bed_around": false, "bed_ahead": 0.0, "outlook": { "times": 2, "empty": 0 }
    }));
    post("", news).await.assert_invalid(&["name"]);
    let page = json!({
        "name": "Page", "days": [0], "starts_at": 480, "every": 30, "until": 600, "on_time": false, "playlist_id": 1,
        "count": 3, "mode": "sequential"
    });
    post("/preview", page.clone()).await.assert_ok().assert_json(json!({ "times": 5, "empty": 5 }));
    let created = post("", page).await;
    created.assert_status(201).assert_json(json!({ "position": 1, "source": "Ads" }));

    db::query!("UPDATE tracks SET category = 'ad' WHERE id = 1").update().await?;
    let ads = json!({ "name": "Ads", "days": [0], "starts_at": 480, "ads": true, "max_seconds": 120, "intro_id": 2, "public": false });
    let break_of = json!({ "ads": ["ad"], "duration_ms": 60_000 });
    post("/preview", ads.clone()).await.assert_ok().assert_json(json!({ "times": 1, "empty": 0, "page": break_of }));
    let created = post("", ads).await;
    created.assert_status(201).assert_json(json!({ "ads": true, "max_seconds": 120, "source": null, "public": false }));
    app.delete("/api/stations/1/interruptions/3").acting_as(&admin).await.assert_status(204);

    let draft = |extra: serde_json::Value| {
        let mut body = json!({ "name": "Draft", "days": [1], "starts_at": 0, "track_id": 1 });
        body.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
        body
    };
    for (extra, field) in [
        (json!({ "days": [] }), "days"),
        (json!({ "days": [7] }), "days"),
        (json!({ "every": 10 }), "until"),
        (json!({ "every": 0, "until": 10 }), "every"),
        (json!({ "starts_at": 1440 }), "starts_at"),
        (json!({ "playlist_id": 1 }), "track_id"),
        (json!({ "track_id": null }), "track_id"),
        (json!({ "track_id": 9 }), "track_id"),
        (json!({ "count": 0 }), "count"),
        (json!({ "bed_id": 9 }), "bed_id"),
        (json!({ "bed_id": 2, "bed_below": 5 }), "bed_below"),
        (json!({ "bed_id": 2, "bed_ahead": 31 }), "bed_ahead"),
        (json!({ "ads": true, "max_seconds": 60 }), "track_id"),
        (json!({ "track_id": null, "ads": true }), "max_seconds"),
        (json!({ "track_id": null, "ads": true, "max_seconds": 9 }), "max_seconds"),
    ] {
        post("", draft(extra)).await.assert_invalid(&[field]);
    }

    let on_air = app.get("/api/stations/1/now").acting_as(&admin).await;
    on_air.assert_json_path("interruption.name", "News").assert_json_path("interruption.on_time", true);
    app.put("/api/stations/1/interruptions/order")
        .acting_as(&admin)
        .json(json!({ "ids": [2, 1] }))
        .await
        .assert_status(204);
    let paused = json!({ "name": "News", "days": [0], "starts_at": 480, "track_id": 1, "active": false });
    app.put("/api/stations/1/interruptions/1")
        .acting_as(&admin)
        .json(paused)
        .await
        .assert_ok()
        .assert_json(json!({ "active": false, "next_at": null, "intro": null }));
    app.get("/api/stations/1/interruptions/1").acting_as(&admin).await.assert_ok().assert_json_path("name", "News");

    app.patch("/api/stations/1")
        .acting_as(&admin)
        .json(json!({ "artist_gap": 1441, "title_gap": -1 }))
        .await
        .assert_invalid(&["artist_gap", "title_gap"]);
    let gaps = json!({ "artist_gap": 60, "title_gap": 180 });
    app.patch("/api/stations/1").acting_as(&admin).json(gaps.clone()).await.assert_ok().assert_json(gaps);

    // The usual volume of a bed is for the new ones, unless the others are to follow.
    let volumes = async || {
        let all = app.get("/api/stations/1/interruptions").acting_as(&admin).await.json();
        let all: Vec<serde_json::Value> = serde_json::from_value(all).unwrap();
        all.iter().map(|each| each["bed_below"].as_i64().unwrap()).collect::<Vec<_>>()
    };
    let set = |body: serde_json::Value| app.patch("/api/stations/1").acting_as(&admin).json(body);
    set(json!({ "bed_below": 41 })).await.assert_invalid(&["bed_below"]);
    set(json!({ "bed_below": 24 })).await.assert_ok().assert_json(json!({ "bed_below": 24 }));
    assert_eq!(volumes().await, [18, 18]);
    post("", draft(json!({}))).await.assert_status(201).assert_json(json!({ "bed_below": 24 }));
    set(json!({ "bed_below": 12, "apply_bed": true })).await.assert_ok();
    assert_eq!(volumes().await, [12, 12, 12]);
    app.delete("/api/stations/1/interruptions/4").acting_as(&admin).await.assert_status(204);

    // The file goes, the interruption stays, and says that it has nothing left.
    db::table("tracks").update(values! { missing: true }).await?;
    app.delete("/api/stations/1/tracks/1").acting_as(&admin).await.assert_status(204);
    app.get("/api/stations/1/interruptions")
        .acting_as(&admin)
        .await
        .assert_json_path("0.name", "Page")
        .assert_json_path("1.source", serde_json::Value::Null)
        .assert_json_path("1.outlook.empty", 1);
    app.delete("/api/stations/1/interruptions/1").acting_as(&admin).await.assert_status(204);
    Ok(())
}

#[laravel::test(app = create)]
async fn the_history_tells_when_ads_aired(app: Application) -> laravel::Result<()> {
    let admin = admin().await?;
    // From 23:30 on 5 January 2026 to 0:30 on the 6th, in Paris.
    db::table("stations").update(values! { timezone: "Europe/Paris" }).await?;
    for (kind, started_at) in [("ad", 1_767_652_200), ("music", 1_767_654_000), ("ad", 1_767_655_800)] {
        db::table("plays")
            .insert(values! {
                station_id: 1, kind: kind, title: "x", path: "x", started_at: started_at, interruption: "Page"
            })
            .await?;
    }
    let count = async |query: &str| {
        let answer = app.get(format!("/api/stations/1/history{query}")).acting_as(&admin).await;
        answer.assert_ok().json()["total"].as_i64()
    };
    assert_eq!(count("").await, Some(3));
    assert_eq!(count("?kind=ad").await, Some(2));
    assert_eq!(count("?kind=ad&from=2026-01-05&to=2026-01-05").await, Some(1));
    assert_eq!(count("?from=2026-01-06").await, Some(2));
    app.get("/api/stations/1/history").acting_as(&admin).await.assert_json_path("data.0.interruption", "Page");
    app.get("/api/stations/1/interruptions/missed").acting_as(&admin).await.assert_ok().assert_json(json!([]));
    Ok(())
}

#[laravel::test(app = create)]
async fn the_station_accepts_only_sensible_settings(app: Application) -> laravel::Result<()> {
    let admin = admin().await?;
    app.post("/api/stations/1/clocks")
        .acting_as(&admin)
        .json(json!({ "name": "Day", "color": 1 }))
        .await
        .assert_status(201);
    app.patch("/api/stations/1")
        .acting_as(&admin)
        .json(json!({ "timezone": "Europe/Paris", "clock_id": 1, "crossfade": 5 }))
        .await
        .assert_ok()
        .assert_json(json!({ "name": "Test radio", "timezone": "Europe/Paris", "crossfade": 5.0, "normalize": true }));
    for (field, value) in [("timezone", json!("Mars/Olympus")), ("crossfade", json!(60)), ("clock_id", json!(9))] {
        app.patch("/api/stations/1")
            .acting_as(&admin)
            .json(json!({ field: value }))
            .await
            .assert_unprocessable()
            .assert_invalid(&[field]);
    }
    app.delete("/api/stations/1/clocks/1").acting_as(&admin).await.assert_status(204);
    app.get("/api/stations/1").acting_as(&admin).await.assert_json(json!({ "clock_id": null }));
    Ok(())
}

#[laravel::test(app = create)]
async fn a_dj_account_never_shows_its_password(app: Application) -> laravel::Result<()> {
    let admin = admin().await?;
    let dj = json!({ "name": "Zoé", "username": "zoe", "password": "a long password" });
    let answer = app.post("/api/stations/1/djs").acting_as(&admin).json(dj).await;
    answer.assert_status(201).assert_json(json!({ "username": "zoe", "enabled": true }));
    answer.assert_dont_see("$2");
    let hash = db::table("djs").value::<String>("password").await?.unwrap_or_default();
    assert!(hash.starts_with("$2"), "stored as a hash");
    app.post("/api/stations/1/djs")
        .acting_as(&admin)
        .json(json!({ "name": "Zoé", "username": "zoe", "password": "short" }))
        .await
        .assert_invalid(&["username", "password"]);
    app.patch("/api/stations/1/djs/1")
        .acting_as(&admin)
        .json(json!({ "enabled": false }))
        .await
        .assert_ok()
        .assert_json(json!({ "enabled": false }));
    Ok(())
}

#[laravel::test(app = create)]
async fn statistics_answer_even_without_a_listener(app: Application) -> laravel::Result<()> {
    let editor = editor().await?;
    app.get("/api/stations/1/statistics")
        .acting_as(&editor)
        .await
        .assert_ok()
        .assert_json_path("current.listens", 0)
        .assert_json_path("unit", "day")
        .assert_json_count_at("periods", 7)
        .assert_json_count_at("retention", 0);
    app.get("/api/stations/1/statistics?from=2024-01-01&to=2026-12-01")
        .acting_as(&editor)
        .await
        .assert_ok()
        .assert_json_path("unit", "month");
    app.get("/api/stations/1/statistics?from=2026-12-02&to=2026-12-01")
        .acting_as(&editor)
        .await
        .assert_invalid(&["from"]);
    app.get("/api/stations/1/statistics?from=1999-12-02&to=2026-12-01")
        .acting_as(&editor)
        .await
        .assert_invalid(&["from"]);
    let live = app.get("/api/stations/1/statistics/live").acting_as(&editor).await;
    live.assert_ok().assert_json(json!({ "listeners": 0, "people": [], "moves": [] }));
    app.get("/api/stations/1/statistics/programming")
        .acting_as(&editor)
        .await
        .assert_ok()
        .assert_json_count_at("tracks", 0);
    Ok(())
}

#[laravel::test(app = create)]
async fn a_day_is_simulated(app: Application) -> laravel::Result<()> {
    let editor = editor().await?;
    app.get("/api/stations/1/simulation")
        .acting_as(&editor)
        .await
        .assert_ok()
        .assert_json(json!({ "plays": [], "cuts": [] }))
        .assert_json_count_at("silences", 1);
    Ok(())
}
