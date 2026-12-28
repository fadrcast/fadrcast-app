// SPDX-License-Identifier: AGPL-3.0-only
//! What AI assistants use: an MCP server at `/mcp`, with an access key of one station instead of a session.
//!
//! Its tools call the API of this application, under `/api/key`: the same handlers as the interface, hence the same
//! checks. A route that is not listed here is out of reach of a key.

mod tools;

use crate::audience::now;
use crate::channels::Channels;
use crate::http::teams::station_member;
use crate::http::{
    clocks, history, interruptions, library, now as on_air, playlists, slots, stations, statistics, tracks,
};
use crate::models::{Access, ApiKey, Category, Member, Role, Station, User};
use crate::tokens;
use laravel::auth::{Authenticate, RequestGuard};
use laravel::container::singleton;
use laravel::http::middleware::{LimitUploads, Throttle};
use laravel::http::{Created, Method, Next, Request, Response, UploadedFile, middleware};
use laravel::model::update;
use laravel::prelude::*;
use rmcp::transport::streamable_http_server::session::local::LocalSessionManager;
use rmcp::transport::streamable_http_server::{StreamableHttpServerConfig, StreamableHttpService};
use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

/// The router of the application, for the tools to call it.
#[derive(Clone, Default)]
pub struct InProcess(Arc<OnceLock<axum::Router>>);

impl InProcess {
    pub fn set(&self, router: axum::Router) {
        let _ = self.0.set(router);
    }
}

/// How long an upload link can be used.
const LINK_LIFE: Duration = Duration::from_secs(15 * 60);

struct Link {
    key_id: i64,
    category: Category,
    /// Not the time of the framework: the tools run outside of its requests.
    expires_at: Instant,
}

/// Links that each let one upload in, for whoever has them. By the hash of their secret.
#[derive(Clone, Default)]
pub struct UploadLinks(Arc<Mutex<HashMap<String, Link>>>);

impl UploadLinks {
    /// The secret part of a new link.
    fn open(&self, key_id: i64, category: Category) -> String {
        let secret = tokens::new_token();
        let mut links = self.0.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        links.retain(|_, link| link.expires_at > Instant::now());
        links.insert(tokens::hash(&secret), Link { key_id, category, expires_at: Instant::now() + LINK_LIFE });
        secret
    }

    fn take(&self, secret: &str) -> Option<Link> {
        let mut links = self.0.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        links.remove(&tokens::hash(secret)).filter(|link| link.expires_at > Instant::now())
    }
}

/// Lets in who shows a key of an assistant, and leaves the key with the request.
#[singleton]
pub struct ApiKeys;

impl RequestGuard for ApiKeys {
    type User = User;

    async fn user(&self, request: &mut Request) -> laravel::Result<Option<User>> {
        let Some(token) = request.bearer_token() else {
            return Ok(None);
        };
        let token = tokens::hash(token);
        let Some(mut key) = ApiKey::query().filter(ApiKey::token.eq(token)).first().await? else {
            return Ok(None);
        };
        let Some(user) = owner(&key).await? else {
            return Ok(None);
        };
        if key.last_used_at.is_none_or(|used| used < now() - 60) {
            update!(key { last_used_at: Some(now()) }).await?;
        }
        request.extensions_mut().insert(key);
        Ok(Some(user))
    }
}

/// Who the key acts as. Nothing once they left the team of its station.
async fn owner(key: &ApiKey) -> laravel::Result<Option<User>> {
    let Some(station) = Station::find(key.station_id).await? else {
        return Ok(None);
    };
    if Member::of(station.team_id, key.user_id).await?.is_none() {
        return Ok(None);
    }
    User::find(key.user_id).await
}

/// A key opens its own station only, and changes nothing there unless it says so.
#[middleware]
async fn key_scope(station: Station, request: Request, next: Next) -> laravel::Result<Response> {
    let key = request.extension::<ApiKey>().ok_or_else(|| laravel::abort(401))?;
    if key.station_id != station.id {
        return Err(laravel::abort(404));
    }
    if key.access == Access::Read && ![Method::GET, Method::HEAD].contains(request.method()) {
        return Err(laravel::abort_with(403, "This access key can only read."));
    }
    Ok(next.run(request).await)
}

/// Under `/api`, without session.
pub fn routes(route: &mut Router) {
    let keyed = route
        .prefix("/key/stations/{station}")
        .middleware(Authenticate::via::<ApiKeys>())
        .middleware(key_scope)
        .middleware(station_member(Role::Editor))
        .scope_bindings();
    keyed.group(|route| {
        route.get("/", stations::show);
        route.get("/now", on_air::show);
        route.get("/history", history::index);
        route.get("/statistics", statistics::audience);
        route.get("/statistics/programming", statistics::programming);
        route.get("/statistics/live", statistics::live);

        route.get("/library/scan", library::status);
        route.post("/library/scan", library::scan);
        route.get("/library/categories", library::categories);
        route.put("/library/categories", library::sort);
        route.get("/tracks", tracks::index);
        route.get("/tracks/{track}", tracks::show);
        route.patch("/tracks/{track}", tracks::update);
        route.put("/tracks/{track}/periods", tracks::set_periods);

        route.get("/playlists", playlists::index);
        route.post("/playlists", playlists::store);
        route.get("/playlists/{playlist}", playlists::show);
        route.patch("/playlists/{playlist}", playlists::update);
        route.put("/playlists/{playlist}/tracks", playlists::replace_tracks);
        route.post("/playlists/{playlist}/tracks", playlists::add_tracks);

        route.get("/clocks", clocks::index);
        route.post("/clocks", clocks::store);
        route.get("/clocks/{clock}", clocks::show);
        route.put("/clocks/{clock}", clocks::update);
        route.get("/slots", slots::index);
        route.post("/slots", slots::store);
        route.put("/slots/{slot}", slots::update);

        route.get("/interruptions", interruptions::index);
        route.post("/interruptions", interruptions::store);
        route.get("/interruptions/missed", interruptions::missed);
        route.post("/interruptions/preview", interruptions::preview);
        route.put("/interruptions/order", interruptions::order);
        route.get("/interruptions/{interruption}", interruptions::show);
        route.put("/interruptions/{interruption}", interruptions::update);
    });
    route
        .post("/uploads/{secret}", upload)
        .middleware(Throttle::per_minute(30).bucket("uploads"))
        .middleware(LimitUploads::megabytes(500));
}

/// Whoever has the link may send: it is what `upload` checks.
#[laravel::input]
#[validate(anyone)]
struct LinkUpload {
    #[validate(required, max_items(50))]
    files: Vec<UploadedFile>,
}

/// Receive the files sent to a link an assistant asked for.
async fn upload(
    Params(secret): Params<String>,
    links: Inject<UploadLinks>,
    channels: Inject<Channels>,
    Valid(input): Valid<LinkUpload>,
) -> laravel::Result<Created<library::Received>> {
    let gone = || laravel::abort_with(404, "This upload link does not exist, was used already or is too old.");
    let link = links.take(&secret).ok_or_else(gone)?;
    let key = ApiKey::find(link.key_id).await?.ok_or_else(gone)?;
    owner(&key).await?.ok_or_else(gone)?;
    let station = Station::find(key.station_id).await?.ok_or_else(gone)?;
    library::receive(&channels, &station, &input.files, link.category).await
}

/// The MCP endpoint. It keeps nothing from one request to the next.
pub async fn serve(inner: Inject<InProcess>, links: Inject<UploadLinks>, request: Request) -> axum::response::Response {
    // The key is what protects it: a browser tricked into calling it has none to show.
    let config = StreamableHttpServerConfig::default()
        .with_legacy_session_mode(false)
        .with_json_response(true)
        .disable_allowed_hosts();
    let (router, links) = (inner.0.get().cloned(), UploadLinks::clone(&links));
    let server = move || Ok(tools::Server::new(router.clone(), links.clone()));
    let service = StreamableHttpService::new(server, Arc::new(LocalSessionManager::default()), config);
    service.handle(request.into_http()).await.map(axum::body::Body::new)
}
