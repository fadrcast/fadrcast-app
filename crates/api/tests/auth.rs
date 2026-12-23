// SPDX-License-Identifier: AGPL-3.0-only
use app::testing::{User, admin, create, editor};
use laravel::testing::prelude::*;

/// Every route of the file, with the group it belongs to.
fn routes() -> Vec<(&'static str, &'static str, String)> {
    let mut group = "";
    let mut routes = Vec::new();
    for line in include_str!("../src/routes.rs").lines() {
        for name in ["guests", "editors", "admins"] {
            if line.starts_with(&format!("fn {name}(")) {
                group = name;
            }
        }
        for method in ["get", "post", "put", "patch", "delete"] {
            if let Some((_, rest)) = line.split_once(&format!("route.{method}(\""))
                && let Some((path, _)) = rest.split_once('"')
                && !group.is_empty()
            {
                let path = path.split('/').map(|part| if part.starts_with('{') { "1" } else { part });
                routes.push((group, method, format!("/api{}", path.collect::<Vec<_>>().join("/"))));
            }
        }
    }
    routes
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
    assert!(routes.len() > 35, "the routes were found");
    for (group, method, path) in routes {
        if group != "guests" {
            request(&app, method, &path).await.assert_unauthorized();
        }
    }
    app.get("/health").await.assert_ok();
    app.get("/api/unknown").await.assert_not_found();
}

#[laravel::test(app = create)]
async fn editors_do_not_touch_people_nor_settings(app: Application) -> laravel::Result<()> {
    let editor = editor().await?;
    for (group, method, path) in routes() {
        if group == "admins" {
            // `404` when the record is looked up first: nothing was done either.
            let status = request(&app, method, &path).acting_as(&editor).await.status().as_u16();
            assert!(status == 403 || status == 404, "{method} {path}: {status}");
        }
    }
    app.get("/api/playlists").acting_as(&editor).await.assert_ok();
    Ok(())
}

#[laravel::test(app = create)]
async fn the_first_administrator_needs_the_code_of_the_server(app: Application) {
    app.get("/api/session").await.assert_ok().assert_json(json!({ "user": null, "setup": true }));
    let form =
        |code: &str| json!({ "code": code, "name": "Ada", "email": "Ada@Example.com", "password": "a long password" });
    app.post("/api/setup").json(form("guess")).await.assert_unprocessable().assert_invalid(&["code"]);
    let created = app.post("/api/setup").json(form(app::testing::setup_code())).await;
    created.assert_ok().assert_json(json!({ "user": { "email": "ada@example.com", "role": "admin" } }));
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
    app.get("/api/now").with_cookies_from(&signed_in).await.assert_ok();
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
    app.patch(&mine).acting_as(&me).json(json!({ "role": "editor" })).await.assert_status(409);
    app.delete(&mine).acting_as(&me).await.assert_status(409);
    let new = json!({ "name": "Bob", "email": "bob@example.com", "password": "a long password", "role": "editor" });
    app.post("/api/users").acting_as(&me).json(new).await.assert_status(201).assert_dont_see("$2");
    assert_eq!(User::query().count().await?, 2);
    Ok(())
}
