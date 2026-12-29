// SPDX-License-Identifier: AGPL-3.0-only
use app::testing::{Role, User, admin, create, editor, member, stranger};
use laravel::db::{self, values};
use laravel::testing::prelude::*;

/// Every route of the file, with the group it belongs to.
fn routes() -> Vec<(&'static str, &'static str, &'static str)> {
    let mut group = "";
    let mut routes = Vec::new();
    for line in include_str!("../src/routes.rs").lines() {
        for name in ["guests", "people", "members", "team_admins", "team_owners", "editors", "admins", "server_admins"]
        {
            if line.starts_with(&format!("fn {name}(")) {
                group = name;
            }
        }
        for method in ["get", "post", "put", "patch", "delete"] {
            if let Some((_, rest)) = line.split_once(&format!("route.{method}(\""))
                && let Some((path, _)) = rest.split_once('"')
                && !group.is_empty()
            {
                routes.push((group, method, path));
            }
        }
    }
    routes
}

/// The address of a route, with `team` and `station` for theirs, and `other` for everything inside.
fn address(path: &str, team: i64, station: i64, other: i64) -> String {
    let parts = path.split('/').map(|part| match part {
        "{team}" => team.to_string(),
        "{station}" => station.to_string(),
        part if part.starts_with('{') => other.to_string(),
        part => part.to_owned(),
    });
    format!("/api{}", parts.collect::<Vec<_>>().join("/"))
}

fn request(app: &Application, method: &str, path: &str) -> laravel::testing::TestRequest {
    match method {
        "get" => app.get(path),
        "post" => app.post(path),
        "put" => app.put(path),
        "patch" => app.patch(path),
        _ => app.delete(path),
    }
    .header("accept", "application/json")
}

#[laravel::test(app = create)]
async fn guests_are_refused_everywhere(app: Application) {
    let routes = routes();
    assert!(routes.len() > 45, "the routes were found");
    for (group, method, path) in routes {
        if group != "guests" {
            request(&app, method, &address(path, 1, 1, 1)).await.assert_unauthorized();
        }
    }
    app.get("/health").await.assert_ok();
    app.get("/api/unknown").await.assert_not_found();
}

#[laravel::test(app = create)]
async fn each_role_has_its_limits(app: Application) -> laravel::Result<()> {
    let editor = editor().await?;
    let admin = member(Role::Admin).await?;
    for (group, method, path) in routes() {
        let path = address(path, 1, 1, 1);
        if ["team_admins", "team_owners", "admins", "server_admins"].contains(&group) {
            request(&app, method, &path).acting_as(&editor).await.assert_forbidden();
        }
        if ["team_owners", "server_admins"].contains(&group) {
            request(&app, method, &path).acting_as(&admin).await.assert_forbidden();
        }
    }
    app.get("/api/stations/1/playlists").acting_as(&editor).await.assert_ok();
    app.patch("/api/stations/1").acting_as(&admin).json(json!({ "name": "New name" })).await.assert_ok();
    Ok(())
}

/// Fill a station with one of everything that a route may name.
async fn furnish(station_id: i64, team_id: i64) -> laravel::Result<()> {
    let table = db::table;
    table("tracks")
        .insert(values! {
            station_id: station_id, path: "a.mp3", title: "a", size: 1, modified_at: 1, fingerprint: "a", added_at: 1
        })
        .await?;
    table("playlists").insert(values! { station_id: station_id, name: "Songs" }).await?;
    table("clocks").insert(values! { station_id: station_id, name: "Day" }).await?;
    table("slots")
        .insert(values! { station_id: station_id, clock_id: station_id, days: "[0]", starts_at: 0, ends_at: 60 })
        .await?;
    table("interruptions")
        .insert(values! { station_id: station_id, name: "Ads", track_id: station_id, days: "[0]", starts_at: 0 })
        .await?;
    table("podcasts").insert(values! { station_id: station_id, url: "https://a.b/c", title: "Talk" }).await?;
    table("remote_files").insert(values! { station_id: station_id, url: "https://a.b/c.mp3" }).await?;
    table("djs").insert(values! { station_id: station_id, name: "Zoé", username: "zoe", password: "x" }).await?;
    table("invitations")
        .insert(
            values! { team_id: team_id, role: "editor", token: format!("{team_id}"), expires_at: 9_999_999_999_i64 },
        )
        .await?;
    Ok(())
}

#[laravel::test(app = create)]
async fn teams_see_nothing_of_each_other(app: Application) -> laravel::Result<()> {
    let admin = admin().await?;
    let other = stranger().await?;
    let session = app.get("/api/session").acting_as(&other).await;
    session.assert_json_path("teams.0.id", 2).assert_json_count_at("teams", 1).assert_dont_see("Test radio");
    let new = json!({ "name": "Rock été", "timezone": "Europe/Paris" });
    app.post("/api/teams/2/stations")
        .acting_as(&other)
        .json(new)
        .await
        .assert_status(201)
        .assert_json(json!({ "id": 2, "mount": "/stream/rock-ete" }));
    furnish(1, 1).await?;
    furnish(2, 2).await?;

    let mut checked = 0;
    for (_, method, path) in routes() {
        let mut wrong = Vec::new();
        if path.contains("{team}") || path.contains("{station}") {
            // Everything of the other team, then the thing of the other team as if it were in mine.
            wrong.push(address(path, 1, 1, 1));
            if path.matches('{').count() > 1 {
                wrong.push(address(path, 2, 2, 1));
            }
        }
        for path in wrong {
            request(&app, method, &path).acting_as(&other).await.assert_not_found();
            checked += 1;
        }
    }
    assert!(checked > 45, "{checked}");

    // Neither in a list nor through what a request contains.
    for (list, count) in
        [("tracks", 1), ("playlists", 1), ("clocks", 1), ("slots", 1), ("interruptions", 1), ("djs", 1)]
    {
        let answer = app.get(format!("/api/stations/2/{list}")).acting_as(&other).await;
        let ids: Vec<i64> = answer
            .json()
            .get("data")
            .cloned()
            .unwrap_or_else(|| answer.json())
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|row| row["id"].as_i64())
            .collect();
        assert_eq!((ids.len(), ids[0]), (count, 2), "{list}");
    }
    let mine = |method: &'static str, path: &str, body: serde_json::Value| {
        request(&app, method, &format!("/api/stations/2{path}")).acting_as(&other).json(body)
    };
    mine("put", "/playlists/2/tracks", json!({ "track_ids": [1] })).await.assert_invalid(&["track_ids"]);
    mine("post", "/playlists/2/tracks", json!({ "track_ids": [1] })).await.assert_invalid(&["track_ids"]);
    let slot = json!({ "clock_id": 1, "days": [1], "starts_at": 0, "ends_at": 60 });
    mine("post", "/slots", slot.clone()).await.assert_invalid(&["clock_id"]);
    mine("put", "/slots/2", slot).await.assert_invalid(&["clock_id"]);
    mine("patch", "", json!({ "clock_id": 1 })).await.assert_invalid(&["clock_id"]);
    let clock = json!({ "name": "Mine", "color": 1, "steps": [{ "playlist_id": 1, "count": 1 }] });
    mine("post", "/clocks", clock.clone()).await.assert_invalid(&["steps.0.playlist_id"]);
    mine("put", "/clocks/2", clock).await.assert_invalid(&["steps.0.playlist_id"]);
    for source in ["track_id", "playlist_id"] {
        let ads = json!({ "name": "Mine", "days": [1], "starts_at": 0, source: 1 });
        mine("post", "/interruptions", ads.clone()).await.assert_invalid(&[source]);
        mine("post", "/interruptions/preview", ads.clone()).await.assert_invalid(&[source]);
        mine("put", "/interruptions/2", ads).await.assert_invalid(&[source]);
    }
    let around = json!({ "name": "Mine", "days": [1], "starts_at": 0, "track_id": 2, "intro_id": 1, "outro_id": 1, "bed_id": 1 });
    mine("post", "/interruptions", around).await.assert_invalid(&["intro_id", "outro_id", "bed_id"]);
    mine("patch", "", json!({ "mount": "/stream/test-radio" })).await.assert_invalid(&["mount"]);

    // Names are free from one station to another.
    app.get("/api/stations/1/playlists").acting_as(&admin).await.assert_json_path("0.name", "Songs");
    app.delete("/api/teams/2").acting_as(&other).await.assert_status(204);
    assert_eq!(db::table("tracks").count().await?, 1, "deleted with its station, and nothing else");
    app.get("/api/stations/1/tracks/1").acting_as(&admin).await.assert_ok();
    Ok(())
}

#[laravel::test(app = create)]
async fn an_invitation_works_once(app: Application) -> laravel::Result<()> {
    let admin = admin().await?;
    let invite = async |role: &str| {
        let answer = app.post("/api/teams/1/invitations").acting_as(&admin).json(json!({ "role": role })).await;
        answer.assert_status(201);
        answer.json()["token"].as_str().unwrap().to_owned()
    };
    let token = invite("editor").await;
    app.get("/api/teams/1").acting_as(&admin).await.assert_json_count_at("invitations", 1).assert_dont_see(&token);
    app.get(format!("/api/invitations/{token}")).await.assert_json(json!({ "team": "ada", "role": "editor" }));
    app.patch("/api/server").acting_as(&admin).json(json!({ "registration": "invitation" })).await.assert_ok();
    let form = json!({ "name": "Bob", "email": "bob@example.com", "password": "a long password" });
    let joined = app.post(format!("/api/invitations/{token}/account")).json(form.clone()).await;
    joined.assert_ok().assert_json_count_at("teams", 2);
    app.get("/api/stations/1/tracks").with_cookies_from(&joined).await.assert_ok();
    app.get(format!("/api/invitations/{token}")).await.assert_not_found();

    let other = stranger().await?;
    let token = invite("admin").await;
    app.post(format!("/api/invitations/{token}")).acting_as(&other).await.assert_status(204);
    app.post(format!("/api/invitations/{token}")).acting_as(&other).await.assert_not_found();
    app.patch("/api/stations/1").acting_as(&other).json(json!({ "crossfade": 1 })).await.assert_ok();

    let token = invite("editor").await;
    db::table("invitations").update(values! { expires_at: 1 }).await?;
    app.get(format!("/api/invitations/{token}")).await.assert_not_found();
    Ok(())
}

#[laravel::test(app = create)]
async fn a_team_always_has_an_owner(app: Application) -> laravel::Result<()> {
    let owner = admin().await?;
    let admin = member(Role::Admin).await?;
    let role = |role: &str| json!({ "role": role });
    // Membership 1 is the owner's, 3 the administrator's in this team.
    app.patch("/api/teams/1/members/1").acting_as(&owner).json(role("editor")).await.assert_status(409);
    app.delete("/api/teams/1/membership").acting_as(&owner).await.assert_status(409);
    for request in [
        app.patch("/api/teams/1/members/1").json(role("editor")),
        app.patch("/api/teams/1/members/3").json(role("owner")),
        app.delete("/api/teams/1/members/1"),
        app.post("/api/teams/1/invitations").json(role("owner")),
    ] {
        request.acting_as(&admin).header("accept", "application/json").await.assert_forbidden();
    }
    // The account may not disappear either, unless someone else owns the team.
    let me = format!("/api/users/{}", owner.id);
    db::table("users").update(values! { is_admin: true }).await?;
    let admin = User::find_or_fail(admin.id).await?;
    app.delete(&me).acting_as(&admin).await.assert_status(409);
    app.patch("/api/teams/1/members/3").acting_as(&owner).json(role("owner")).await.assert_status(204);
    app.delete(&me).acting_as(&admin).await.assert_status(204);
    app.get("/api/stations/1").acting_as(&admin).await.assert_ok();
    Ok(())
}

#[laravel::test(app = create)]
async fn the_first_administrator_needs_the_code_of_the_server(app: Application) {
    app.get("/api/session").await.assert_ok().assert_json(json!({ "user": null, "setup": true }));
    let form =
        |code: &str| json!({ "code": code, "name": "Ada", "email": "Ada@Example.com", "password": "a long password" });
    app.post("/api/setup").json(form("guess")).await.assert_unprocessable().assert_invalid(&["code"]);
    let created = app.post("/api/setup").json(form(app::testing::setup_code())).await;
    created.assert_ok().assert_json(json!({ "user": { "email": "ada@example.com", "is_admin": true } }));
    created.assert_json_path("teams.0.role", "owner").assert_json_path("teams.0.stations.0.name", "Test radio");
    app.get("/api/session").with_cookies_from(&created).await.assert_json(json!({ "setup": false }));
    app.post("/api/setup").json(form(app::testing::setup_code())).await.assert_status(409);
}

#[laravel::test(app = create)]
async fn people_sign_in_and_out(app: Application) -> laravel::Result<()> {
    let user = editor().await?;
    let login = |password: &str| json!({ "email": user.email, "password": password });
    app.post("/api/session").json(login("wrong")).await.assert_unprocessable().assert_guest();
    let signed_in = app.post("/api/session").json(login("a long password")).await;
    signed_in.assert_ok().assert_authenticated_as(&user).assert_dont_see("$2");
    app.get("/api/stations/1/now").with_cookies_from(&signed_in).await.assert_ok();
    app.delete("/api/session").with_cookies_from(&signed_in).await.assert_status(204).assert_guest();
    for _ in 0..5 {
        app.post("/api/session").json(login("wrong")).await.assert_unprocessable();
    }
    // The right password does not help any more.
    app.post("/api/session").json(login("a long password")).await.assert_unprocessable().assert_guest();
    Ok(())
}

#[laravel::test(app = create)]
async fn there_is_always_an_administrator(app: Application) -> laravel::Result<()> {
    let me = admin().await?;
    let mine = format!("/api/users/{}", me.id);
    app.patch(&mine).acting_as(&me).json(json!({ "is_admin": false })).await.assert_status(409);
    app.delete(&mine).acting_as(&me).await.assert_status(409);
    let new = json!({ "name": "Bob", "email": "bob@example.com", "password": "a long password" });
    app.post("/api/users").acting_as(&me).json(new).await.assert_status(201).assert_dont_see("$2");
    assert_eq!(User::query().count().await?, 2);
    Ok(())
}
