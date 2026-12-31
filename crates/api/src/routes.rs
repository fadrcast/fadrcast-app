// SPDX-License-Identifier: AGPL-3.0-only
use crate::guard;
use crate::http::auth::{self, admins_only};
use crate::http::public as public_api;
use crate::http::teams::{station_member, team_member};
use crate::http::{
    clocks, covers, directory, djs, engine, events, geo, history, interface, interruptions, invitations, keys, library,
    now, playlists, podcasts, points, registration, remote_files, server, simulation, slots, standby, stations,
    statistics, teams, tracks, upcoming, updates, users,
};
use crate::mcp::{self, ApiKeys};
use crate::models::Role;
use crate::simulation::PATIENCE;
use laravel::auth::Authenticate;
use laravel::http::middleware::{LimitUploads, Throttle, Timeout};
use laravel::prelude::*;
use serde_json::json;

/// Without session.
pub fn public(route: &mut Router) {
    route.get("/health", health);
    route.get("/health/stream", guard::health);
    route.get("/health/stream/{station}", guard::station_health);
    route.get("/covers/{name}", covers::show);
    route.get("/stations/{station}/cover", covers::on_air);
    route.get("/stations/{station}/logo.jpg", covers::logo);
    // For AI assistants, with an access key instead of a session.
    route.any("/mcp", mcp::serve).middleware(Authenticate::via::<ApiKeys>());
    // Everything else is a file or a page of the interface.
    route.fallback(interface::show);
}

/// Read-only, for the sites and applications of anyone: no session, any origin. Others rely on these answers: a change
/// that breaks them needs a `/v2`.
fn v1(route: &mut Router) {
    let limit = Throttle::per_minute(120).bucket("v1");
    route.prefix("/v1/stations/{station}").middleware(limit).group(|route| {
        route.get("/now", public_api::now);
        route.get("/history", public_api::history);
        route.get("/schedule", public_api::schedule);
    });
}

/// Without session, under `/api`.
pub fn stateless(route: &mut Router) {
    v1(route);
    mcp::routes(route);
}

/// With session and protection against forged requests. Tests read the groups below in this file: each route is
/// refused to those who are not in its group, and to the members of other teams.
pub fn api(route: &mut Router) {
    route.prefix("/api").group(|route| {
        guests(route);
        // Whatever comes after a station or a team in the address belongs to it, or is not found.
        route.middleware(Authenticate).scope_bindings().group(|route| {
            people(route);
            route.middleware(team_member(Role::Editor)).group(members);
            route.middleware(team_member(Role::Admin)).group(team_admins);
            route.middleware(team_member(Role::Owner)).group(team_owners);
            route.middleware(station_member(Role::Editor)).group(editors);
            route.middleware(station_member(Role::Admin)).group(admins);
            route.middleware(admins_only).group(server_admins);
        });
    });
}

fn guests(route: &mut Router) {
    route.get("/session", auth::session);
    route.post("/session", auth::login);
    route.post("/setup", auth::setup);
    route.middleware(Throttle::per_minute(10).bucket("emails")).group(|route| {
        route.post("/registrations", registration::ask_account);
        route.post("/password/forgotten", registration::ask_password);
    });
    route.get("/links/{token}", registration::show);
    route.post("/links/{token}/account", registration::create_account);
    route.post("/links/{token}/password", registration::choose_password);
    route.get("/invitations/{token}", invitations::show);
    route.post("/invitations/{token}/account", invitations::register);
}

/// Anyone who is signed in, about themselves.
fn people(route: &mut Router) {
    route.delete("/session", auth::logout);
    route.get("/changelog", updates::changelog);
    route.put("/password", auth::change_password);
    route.delete("/account", auth::destroy);
    route.post("/invitations/{token}", invitations::accept);
    route.get("/teams", teams::index);
    route.post("/teams", teams::store);
}

fn members(route: &mut Router) {
    route.get("/teams/{team}", teams::show);
    route.delete("/teams/{team}/membership", teams::leave);
}

fn team_admins(route: &mut Router) {
    route.patch("/teams/{team}", teams::update);
    route.patch("/teams/{team}/members/{member}", teams::update_member);
    route.delete("/teams/{team}/members/{member}", teams::destroy_member);
    route.post("/teams/{team}/invitations", invitations::store);
    route.delete("/teams/{team}/invitations/{invitation}", invitations::destroy);
    route.post("/teams/{team}/stations", stations::store);
}

fn team_owners(route: &mut Router) {
    route.delete("/teams/{team}", teams::destroy);
}

fn editors(route: &mut Router) {
    // Each one makes the server open an address.
    let outside = Throttle::per_minute(30).bucket("outside");
    route.get("/stations/{station}", stations::show);
    route.get("/stations/{station}/now", now::show);
    route.get("/stations/{station}/events", events::follow);
    route.get("/stations/{station}/history", history::index);
    route
        .get("/stations/{station}/simulation", simulation::show)
        .middleware((Throttle::per_minute(10).bucket("simulation"), Timeout::after(PATIENCE * 2)));
    route.get("/stations/{station}/engine", engine::status);
    route.post("/stations/{station}/engine/skip", engine::skip);
    route.delete("/stations/{station}/upcoming", upcoming::redraw);
    route.put("/stations/{station}/upcoming/{id}", upcoming::replace);
    route.delete("/stations/{station}/upcoming/{id}", upcoming::remove);

    route.get("/stations/{station}/library/scan", library::status);
    route.post("/stations/{station}/library/scan", library::scan);
    route.post("/stations/{station}/library/files", library::upload).middleware(LimitUploads::megabytes(500));
    route.delete("/stations/{station}/library/files", library::delete);
    route.post("/stations/{station}/library/usage", library::usage);
    route.get("/stations/{station}/library/categories", library::categories);
    route.get("/stations/{station}/library/variety", library::variety);
    route.put("/stations/{station}/library/categories", library::sort);
    route.get("/stations/{station}/tracks", tracks::index);
    route.get("/stations/{station}/tracks/{track}", tracks::show);
    route.patch("/stations/{station}/tracks/{track}", tracks::update);
    route.post("/stations/{station}/tracks/{track}/cover", covers::set_track).middleware(LimitUploads::megabytes(11));
    route.delete("/stations/{station}/tracks/{track}/cover", covers::clear_track);
    route.put("/stations/{station}/tracks/{track}/periods", tracks::set_periods);
    route.put("/stations/{station}/tracks/{track}/points", points::set);
    route.get("/stations/{station}/tracks/{track}/waveform", points::waveform);
    route.get("/stations/{station}/tracks/{track}/excerpt", points::listen);
    route.get("/stations/{station}/tracks/{track}/file", points::file);
    route.delete("/stations/{station}/tracks/{track}", tracks::destroy);

    route.get("/stations/{station}/clocks", clocks::index);
    route.post("/stations/{station}/clocks", clocks::store);
    route.get("/stations/{station}/clocks/{clock}", clocks::show);
    route.put("/stations/{station}/clocks/{clock}", clocks::update);
    route.delete("/stations/{station}/clocks/{clock}", clocks::destroy);
    route.get("/stations/{station}/interruptions", interruptions::index);
    route.post("/stations/{station}/interruptions", interruptions::store);
    route.get("/stations/{station}/interruptions/missed", interruptions::missed);
    route.post("/stations/{station}/interruptions/preview", interruptions::preview);
    route.put("/stations/{station}/interruptions/order", interruptions::order);
    route.get("/stations/{station}/interruptions/{interruption}", interruptions::show);
    route.put("/stations/{station}/interruptions/{interruption}", interruptions::update);
    route.delete("/stations/{station}/interruptions/{interruption}", interruptions::destroy);
    route.get("/stations/{station}/playlists", playlists::index);
    route.post("/stations/{station}/playlists", playlists::store);
    route.get("/stations/{station}/playlists/{playlist}", playlists::show);
    route.patch("/stations/{station}/playlists/{playlist}", playlists::update);
    route.delete("/stations/{station}/playlists/{playlist}", playlists::destroy);
    route.put("/stations/{station}/playlists/{playlist}/tracks", playlists::replace_tracks);
    route.post("/stations/{station}/playlists/{playlist}/tracks", playlists::add_tracks);

    route.get("/stations/{station}/podcasts", podcasts::index);
    route.post("/stations/{station}/podcasts", podcasts::store).middleware(outside.clone());
    route.post("/stations/{station}/podcasts/preview", podcasts::preview).middleware(outside.clone());
    route.get("/stations/{station}/podcasts/{podcast}", podcasts::show);
    route.put("/stations/{station}/podcasts/{podcast}", podcasts::update);
    route.post("/stations/{station}/podcasts/{podcast}/check", podcasts::check);
    route.post("/stations/{station}/podcasts/{podcast}/playlist", podcasts::restore_playlist);
    route.delete("/stations/{station}/podcasts/{podcast}", podcasts::destroy);

    route.get("/stations/{station}/remote-files", remote_files::index);
    route.post("/stations/{station}/remote-files", remote_files::store).middleware(outside);
    route.put("/stations/{station}/remote-files/{remote_file}", remote_files::update);
    route.post("/stations/{station}/remote-files/{remote_file}/check", remote_files::check);
    route.delete("/stations/{station}/remote-files/{remote_file}", remote_files::destroy);

    route.get("/stations/{station}/slots", slots::index);
    route.post("/stations/{station}/slots", slots::store);
    route.put("/stations/{station}/slots/{slot}", slots::update);
    route.delete("/stations/{station}/slots/{slot}", slots::destroy);

    route.get("/stations/{station}/statistics", statistics::audience);
    route.get("/stations/{station}/statistics/programming", statistics::programming);
    route.get("/stations/{station}/statistics/live", statistics::live);
}

fn admins(route: &mut Router) {
    route.patch("/stations/{station}", stations::update);
    route.delete("/stations/{station}", stations::destroy);
    route.post("/stations/{station}/cover", covers::set_station).middleware(LimitUploads::megabytes(11));
    route.delete("/stations/{station}/cover", covers::clear_station);
    route.post("/stations/{station}/engine/start", engine::start);
    route.post("/stations/{station}/engine/stop", engine::stop);

    route.get("/stations/{station}/directory", directory::show);
    route.put("/stations/{station}/directory", directory::update);
    route.get("/stations/{station}/geo", geo::show);
    route.put("/stations/{station}/geo", geo::update);
    route.post("/stations/{station}/geo/message", geo::set_message).middleware(LimitUploads::megabytes(11));
    route.delete("/stations/{station}/geo/message", geo::clear_message);

    route.get("/stations/{station}/standby", standby::show);
    route.post("/stations/{station}/standby/sound", standby::set_sound).middleware(LimitUploads::megabytes(51));
    route.delete("/stations/{station}/standby/sound", standby::clear_sound);

    route.get("/stations/{station}/keys", keys::index);
    route.post("/stations/{station}/keys", keys::store);
    route.delete("/stations/{station}/keys/{api_key}", keys::destroy);

    route.get("/stations/{station}/djs", djs::index);
    route.post("/stations/{station}/djs", djs::store);
    route.patch("/stations/{station}/djs/{dj}", djs::update);
    route.delete("/stations/{station}/djs/{dj}", djs::destroy);
}

/// Those who manage the accounts of the server, and nothing in the teams of the others.
fn server_admins(route: &mut Router) {
    route.get("/server", server::show);
    route.patch("/server", server::update);
    route.get("/updates", updates::show);
    route.post("/updates", updates::install);
    route.patch("/updates", updates::automate);
    route.post("/updates/check", updates::check).middleware(Throttle::per_minute(10).bucket("updates"));
    route.post("/updates/postpone", updates::postpone);
    route.get("/users", users::index);
    route.post("/users", users::store);
    route.patch("/users/{user}", users::update);
    route.delete("/users/{user}", users::destroy);
}

async fn health() -> Json<serde_json::Value> {
    Json(json!({ "status": "ok", "version": env!("CARGO_PKG_VERSION") }))
}
