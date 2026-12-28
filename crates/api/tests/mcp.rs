// SPDX-License-Identifier: AGPL-3.0-only
//! AI assistants: their keys, and the tools they call over MCP.

use app::testing::{Role, admin, create, editor, member, station};
use laravel::db::{self, values};
use laravel::http::client::Attachment;
use laravel::testing::prelude::*;
use serde_json::{Value, json};

async fn key(app: &Application, access: &str) -> laravel::Result<String> {
    let body = json!({ "name": format!("{access} assistant"), "access": access });
    let answer = app
        .post("/api/stations/1/keys")
        .acting_as(&admin().await?)
        .header("accept", "application/json")
        .json(body)
        .await;
    Ok(answer.assert_status(201).json()["secret"].as_str().unwrap().to_owned())
}

async fn rpc(app: &Application, key: &str, method: &str, params: Value) -> Value {
    app.post("/mcp")
        .header("authorization", format!("Bearer {key}"))
        .header("host", "radio.test")
        .json(json!({ "jsonrpc": "2.0", "id": 1, "method": method, "params": params }))
        .header("accept", "application/json, text/event-stream")
        .await
        .assert_ok()
        .json()
}

/// What a tool answers, and whether it refused.
async fn tool(app: &Application, key: &str, name: &str, arguments: Value) -> (bool, Value) {
    let answer = rpc(app, key, "tools/call", json!({ "name": name, "arguments": arguments })).await;
    let result = &answer["result"];
    let text = result["content"][0]["text"].as_str().unwrap_or_else(|| panic!("{name}: {answer}"));
    let refused = result["isError"].as_bool().unwrap_or(false);
    (refused, serde_json::from_str(text).unwrap_or_else(|_| text.into()))
}

async fn done(app: &Application, key: &str, name: &str, arguments: Value) -> Value {
    let (refused, answer) = tool(app, key, name, arguments).await;
    assert!(!refused, "{name}: {answer}");
    answer
}

async fn names(app: &Application, key: &str) -> Vec<String> {
    let answer = rpc(app, key, "tools/list", json!({})).await;
    let tools = answer["result"]["tools"].as_array().unwrap().clone();
    tools.iter().map(|tool| tool["name"].as_str().unwrap().to_owned()).collect()
}

async fn track(id: i64, title: &str) -> laravel::Result<()> {
    db::table("tracks")
        .insert(values! {
            id: id, station_id: 1, path: format!("{id}.mp3"), title: title, category: "music",
            duration_ms: 200_000, size: 1, modified_at: 1, fingerprint: format!("{id}"), added_at: 1
        })
        .await?;
    Ok(())
}

#[laravel::test(app = create)]
async fn only_a_key_opens_the_door(app: Application) -> laravel::Result<()> {
    station().await?;
    let body = json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list" });
    app.post("/mcp").header("accept", "application/json").json(body.clone()).await.assert_unauthorized();
    app.post("/mcp")
        .header("authorization", "Bearer fdr_wrong")
        .header("accept", "application/json")
        .json(body)
        .await
        .assert_unauthorized();
    // A session of the interface is not a key.
    app.get("/api/key/stations/1")
        .acting_as(&admin().await?)
        .header("accept", "application/json")
        .await
        .assert_unauthorized();
    app.get("/.well-known/oauth-protected-resource").await.assert_not_found();

    let secret = key(&app, "read").await?;
    let started = rpc(
        &app,
        &secret,
        "initialize",
        json!({ "protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": { "name": "t", "version": "1" } }),
    )
    .await;
    assert_eq!(started["result"]["serverInfo"]["name"], "fadrcast");

    let admin = admin().await?;
    let listed = app.get("/api/stations/1/keys").acting_as(&admin).header("accept", "application/json").await;
    let listed = listed.assert_ok().json();
    assert_eq!(listed[0]["access"], "read");
    assert!(listed[0]["last_used_at"].is_number());
    assert!(listed[0].get("token").is_none() && listed[0].get("secret").is_none());
    // Only those who run the station hand out keys.
    app.get("/api/stations/1/keys")
        .acting_as(&editor().await?)
        .header("accept", "application/json")
        .await
        .assert_forbidden();

    app.delete("/api/stations/1/keys/1")
        .acting_as(&admin)
        .header("accept", "application/json")
        .await
        .assert_status(204);
    app.get("/api/key/stations/1")
        .header("authorization", format!("Bearer {secret}"))
        .header("accept", "application/json")
        .await
        .assert_unauthorized();
    Ok(())
}

#[laravel::test(app = create)]
async fn a_key_stays_within_what_it_was_given(app: Application) -> laravel::Result<()> {
    station().await?;
    track(1, "Blue").await?;
    let read = key(&app, "read").await?;
    let listed = names(&app, &read).await;
    assert!(listed.contains(&"search_tracks".into()) && !listed.contains(&"update_track".into()), "{listed:?}");
    let answer =
        rpc(&app, &read, "tools/call", json!({ "name": "create_playlist", "arguments": { "name": "x" } })).await;
    assert!(answer["error"].is_object(), "{answer}");
    // The same by the door the tools use.
    let request = |method: &str, path: &str| {
        let request = if method == "post" { app.post(path) } else { app.delete(path) };
        request.header("authorization", format!("Bearer {read}")).header("accept", "application/json")
    };
    request("post", "/api/key/stations/1/playlists").json(json!({ "name": "x" })).await.assert_forbidden();

    let edit = key(&app, "edit").await?;
    assert!(names(&app, &edit).await.contains(&"update_track".into()));
    // Nothing that deletes, nor anything of the server.
    for path in ["/api/key/stations/1/tracks/1", "/api/key/stations/1/engine/stop"] {
        let answer = app
            .delete(path)
            .header("authorization", format!("Bearer {edit}"))
            .header("accept", "application/json")
            .await;
        assert!([404, 405].contains(&answer.status().as_u16()), "{path}");
    }
    // Another station of the same person.
    let admin = admin().await?;
    app.post("/api/teams/1/stations")
        .acting_as(&admin)
        .header("accept", "application/json")
        .json(json!({ "name": "Rock", "timezone": "UTC" }))
        .await
        .assert_status(201);
    app.get("/api/key/stations/2")
        .header("authorization", format!("Bearer {edit}"))
        .header("accept", "application/json")
        .await
        .assert_not_found();

    // Once out of the team, the keys someone made stop working.
    let second = member(Role::Admin).await?;
    let body = json!({ "name": "theirs" });
    let theirs =
        app.post("/api/stations/1/keys").acting_as(&second).header("accept", "application/json").json(body).await;
    let theirs = theirs.assert_status(201).json()["secret"].as_str().unwrap().to_owned();
    done(&app, &theirs, "get_station", json!({})).await;
    let id = second.id;
    db::query!("DELETE FROM members WHERE user_id = {id}").delete().await?;
    app.get("/api/key/stations/1")
        .header("authorization", format!("Bearer {theirs}"))
        .header("accept", "application/json")
        .await
        .assert_unauthorized();
    Ok(())
}

#[laravel::test(app = create)]
async fn an_assistant_runs_the_library_and_the_program(app: Application) -> laravel::Result<()> {
    station().await?;
    track(1, "Nuit bleue & calme").await?;
    track(2, "Matin").await?;
    let key = key(&app, "edit").await?;

    let found =
        done(&app, &key, "search_tracks", json!({ "search": "bleue & c", "per_page": 5, "descending": true })).await;
    assert_eq!(found["data"].as_array().unwrap().len(), 1, "{found}");
    assert!(found["data"][0].get("fingerprint").is_none());
    let track = done(&app, &key, "update_track", json!({ "track_id": 1, "artist": "Ada" })).await;
    assert_eq!((&track["artist"], &track["title"]), (&json!("Ada"), &json!("Nuit bleue & calme")));

    let playlist = done(&app, &key, "create_playlist", json!({ "name": "Nuit" })).await;
    let id = playlist["id"].clone();
    done(&app, &key, "add_playlist_tracks", json!({ "playlist_id": id, "track_ids": [1, 2] })).await;
    done(&app, &key, "set_playlist_tracks", json!({ "playlist_id": id, "track_ids": [2, 1] })).await;
    let read = done(&app, &key, "get_playlist", json!({ "playlist_id": id, "offset": 1, "limit": 1 })).await;
    assert_eq!((&read["total"], &read["tracks"][0]["id"]), (&json!(2), &json!(1)), "{read}");

    let steps = json!([{ "playlist_id": id, "count": 3 }]);
    let clock = done(&app, &key, "create_clock", json!({ "name": "Soir", "color": 2, "steps": steps })).await;
    let renamed = done(&app, &key, "update_clock", json!({ "clock_id": clock["id"], "name": "Nuit" })).await;
    assert_eq!(
        (&renamed["name"], &renamed["color"], &renamed["steps"][0]["count"]),
        (&json!("Nuit"), &json!(2), &json!(3))
    );

    let slot = json!({ "clock_id": clock["id"], "days": [0, 1], "starts_at": 1200, "ends_at": 120 });
    let slot = done(&app, &key, "create_slot", slot).await;
    let moved = done(&app, &key, "update_slot", json!({ "slot_id": slot["id"], "starts_at": 1260 })).await;
    assert_eq!((&moved["starts_at"], &moved["ends_at"], &moved["days"]), (&json!(1260), &json!(120), &json!([0, 1])));

    let news = json!({ "name": "Flash", "days": [0], "starts_at": 480, "track_id": 2, "public": false, "bed_id": 1, "bed_below": 15 });
    let news = done(&app, &key, "create_interruption", news).await;
    let paused =
        done(&app, &key, "update_interruption", json!({ "interruption_id": news["id"], "active": false })).await;
    for (field, expected) in
        [("active", json!(false)), ("public", json!(false)), ("track_id", json!(2)), ("bed_below", json!(15))]
    {
        assert_eq!(paused[field], expected, "{field}: {paused}");
    }
    let changed = json!({ "interruption_id": news["id"], "track_id": null, "playlist_id": id });
    let changed = done(&app, &key, "update_interruption", changed).await;
    assert_eq!(changed["source"], "Nuit");
    done(&app, &key, "order_interruptions", json!({ "ids": [news["id"]] })).await;
    done(&app, &key, "preview_interruption", json!({ "days": [0], "starts_at": 480, "track_id": 2 })).await;

    for name in ["get_now", "get_station", "list_playlists", "list_clocks", "list_slots", "list_interruptions"] {
        done(&app, &key, name, json!({})).await;
    }
    for name in ["list_missed_interruptions", "count_tracks", "get_scan_status", "get_live_listeners"] {
        done(&app, &key, name, json!({})).await;
    }
    done(&app, &key, "get_history", json!({ "from": "2026-12-01", "kind": "music" })).await;
    done(&app, &key, "get_audience", json!({ "unit": "day" })).await;
    done(&app, &key, "get_programming_audience", json!({})).await;

    // Why it was refused, in words.
    let (refused, why) = tool(&app, &key, "create_playlist", json!({ "name": "Nuit" })).await;
    assert!(refused && why.as_str().unwrap().starts_with("422"), "{why}");
    let (refused, why) = tool(&app, &key, "update_track", json!({ "track_id": 1, "titel": "x" })).await;
    assert!(refused && why == "Unknown argument: titel.", "{why}");
    let (refused, why) = tool(&app, &key, "get_track", json!({ "track_id": 99 })).await;
    assert!(refused && why.as_str().unwrap().starts_with("404"), "{why}");
    Ok(())
}

#[laravel::test(app = create)]
async fn a_link_lets_one_upload_in(app: Application) -> laravel::Result<()> {
    station().await?;
    let key = key(&app, "edit").await?;
    let link = done(&app, &key, "create_upload_link", json!({ "category": "jingle" })).await;
    let url = link["url"].as_str().unwrap();
    assert!(url.starts_with("http://radio.test/api/uploads/"), "{url}");
    let path = url.trim_start_matches("http://radio.test");
    // Ten frames of silence: MPEG-1 layer III, 128 kb/s, 44.1 kHz.
    let mut frame = vec![0; 417];
    frame[..4].copy_from_slice(&[0xFF, 0xFB, 0x90, 0x64]);
    let file = Attachment::from_data(frame.repeat(10), "jingle.mp3");
    let sent = app.post(path).header("accept", "application/json").attach("files[]", file.clone()).await;
    assert!(sent.assert_status(201).json()["files"][0].as_str().unwrap().ends_with("jingle.mp3"));
    app.post(path).header("accept", "application/json").attach("files[]", file).await.assert_not_found();
    Ok(())
}
