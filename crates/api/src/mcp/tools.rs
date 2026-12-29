// SPDX-License-Identifier: AGPL-3.0-only
//! The tools: most of them are one call of the API under `/api/key`.

use super::{LINK_LIFE, UploadLinks};
use crate::models::{Access, ApiKey, Category};
use axum::body::{Body, to_bytes};
use axum::extract::ConnectInfo;
use axum::http::{Method, Request, header, request::Parts};
use rmcp::ErrorData;
use rmcp::handler::server::ServerHandler;
use rmcp::model::{
    CallToolRequestParams, CallToolResponse, CallToolResult, ContentBlock, Implementation, JsonObject, ListToolsResult,
    PaginatedRequestParams, ServerCapabilities, ServerConfig, Tool, ToolAnnotations,
};
use rmcp::service::{RequestContext, RoleServer};
use serde_json::{Map, Value, json};
use std::net::SocketAddr;
use std::sync::Arc;
use tower::ServiceExt;

const INSTRUCTIONS: &str = "\
Fadrcast is a webradio automation. These tools act on one station; get_station and get_now say which.

- Every track has a category: music, jingle, podcast, ad or filler. A playlist holds one category.
- A filler plays by itself when less than two minutes are left before something that starts on time, and no track is
  short enough. Fillers go in no playlist.
- A clock is a round of steps (so many tracks of a playlist), played again and again. Slots say when a clock is on \
air in the week. Outside of them the station plays its default clock.
- An interruption plays at a given time over the clocks: news, ads, time signal.
- Days go from 0 (Monday) to 6 (Sunday). Times of day are minutes since midnight, in the time zone of the station.
- Changes are heard after the track on air: the radio does not need a restart.
- Nothing can be deleted here, and the station cannot be started or stopped: that is done in the interface.
- To add files of your computer to the library, ask create_upload_link, then send them with curl.";

#[derive(Clone, Copy)]
enum Call {
    Get,
    Post,
    Put,
    Patch,
    /// A `Put` of the whole thing, read first: what is not given stays as it is.
    Change,
    /// The same for a slot, which is only listed.
    ChangeSlot,
    UploadLink,
}

struct Spec {
    name: &'static str,
    about: &'static str,
    /// Offered to keys that may change things only.
    edits: bool,
    call: Call,
    /// Under the station. `{name}` is taken from the arguments.
    path: &'static str,
    /// Every argument the tool knows.
    properties: Value,
    required: &'static [&'static str],
}

fn specs() -> Vec<Spec> {
    let id = |what: &str| json!({ "type": "integer", "description": what });
    let text = |what: &str| json!({ "type": "string", "description": what });
    let choice = |values: &[&str]| json!({ "type": "string", "enum": values });
    let number = |from: i64, to: i64| json!({ "type": "integer", "minimum": from, "maximum": to });
    let maybe = |kind: &str, what: &str| json!({ "type": [kind, "null"], "description": what });
    let category = || choice(&["music", "jingle", "podcast", "ad", "filler"]);
    let ids = || json!({ "type": "array", "items": { "type": "integer" } });
    let flag = |what: &str| json!({ "type": "boolean", "description": what });
    let day = || text("YYYY-MM-DD, a day at the station");
    let days = || json!({ "type": "array", "items": number(0, 6), "description": "0 is Monday, 6 is Sunday" });
    let minute = |what: &str| json!({ "type": "integer", "minimum": 0, "maximum": 1440, "description": what });
    let page = || json!({ "type": "integer", "minimum": 1 });

    let steps = json!({
        "type": "array",
        "description": "In the order they play",
        "items": {
            "type": "object",
            "properties": {
                "playlist_id": { "type": "integer" },
                "count": number(1, 1440),
                "mode": choice(&["shuffle", "sequential", "latest"]),
            },
            "required": ["playlist_id", "count"],
        },
    });
    let clock = json!({
        "name": text("Name of the clock"),
        "color": number(1, 8),
        "steps": steps,
    });
    let slot = json!({
        "clock_id": id("The clock it puts on air"),
        "days": days(),
        "starts_at": minute("Minutes since midnight"),
        "ends_at": minute("At or before the start: on the next day"),
        "on_time": flag("Cut the track on air when it starts"),
    });
    let interruption = json!({
        "name": text("Name of the interruption"),
        "active": flag("A paused one does not play"),
        "public": flag("Whether the public API shows it"),
        "days": days(),
        "starts_at": minute("Minutes since midnight"),
        "every": maybe("integer", "Minutes between two times. Goes with `until`"),
        "until": maybe("integer", "Last minute of the day it repeats. Goes with `every`"),
        "on_time": flag("Cut the track on air, or wait for its end"),
        "track_id": maybe("integer", "Plays this file. Give exactly one of track_id, playlist_id, ads"),
        "playlist_id": maybe("integer", "Plays tracks of this playlist"),
        "ads": flag("Plays the ads of the moment"),
        "max_seconds": maybe("integer", "Longest the ads may last, 10 to 3600. Required with `ads`"),
        "count": number(1, 100),
        "mode": choice(&["shuffle", "sequential", "latest"]),
        "intro_id": maybe("integer", "Track played before"),
        "outro_id": maybe("integer", "Track played after"),
        "bed_id": maybe("integer", "Music looped under the voices"),
        "bed_below": maybe("integer", "Decibels under the voices, 6 to 40. The station's value if not given"),
        "bed_around": flag("Whether the bed also plays under intro and outro"),
        "bed_ahead": { "type": "number", "minimum": 0, "maximum": 30, "description": "Seconds the bed is heard alone first" },
    });
    let with = |key: &str, value: Value, base: &Value| {
        let mut base = base.clone();
        base[key] = value;
        base
    };

    let spec = |name, about, edits, call, path, properties, required| Spec {
        name,
        about,
        edits,
        call,
        path,
        properties,
        required,
    };
    use Call::{Change, ChangeSlot, Get, Patch, Post, Put, UploadLink};
    vec![
        spec("get_station", "The station and its settings.", false, Get, "", json!({}), &[]),
        spec("get_now", "What is on air now, what comes next, the listeners.", false, Get, "/now", json!({}), &[]),
        spec(
            "search_tracks",
            "Search the library. Results come by pages.",
            false,
            Get,
            "/tracks",
            json!({
                "search": text("In title, artist, album or file name"),
                "category": category(),
                "state": choice(&["playable", "missing", "error", "upcoming", "current", "over"]),
                "outside": id("Leave out the tracks of this playlist"),
                "sort": choice(&["artist", "title", "duration", "added"]),
                "descending": flag("Reverse order"),
                "per_page": number(1, 200),
                "page": page(),
            }),
            &[],
        ),
        spec(
            "get_track",
            "Everything about a track.",
            false,
            Get,
            "/tracks/{track_id}",
            json!({ "track_id": id("Track") }),
            &["track_id"],
        ),
        spec("count_tracks", "How many tracks each category has.", false, Get, "/library/categories", json!({}), &[]),
        spec(
            "get_scan_status",
            "Where the reading of the music folder is.",
            false,
            Get,
            "/library/scan",
            json!({}),
            &[],
        ),
        spec("list_playlists", "Playlists with their size and duration.", false, Get, "/playlists", json!({}), &[]),
        spec(
            "get_playlist",
            "A playlist and its tracks, in order.",
            false,
            Get,
            "/playlists/{playlist_id}",
            json!({ "playlist_id": id("Playlist"), "offset": { "type": "integer", "minimum": 0 }, "limit": number(1, 500) }),
            &["playlist_id"],
        ),
        spec("list_clocks", "Clocks and their steps.", false, Get, "/clocks", json!({}), &[]),
        spec(
            "get_clock",
            "A clock and its steps.",
            false,
            Get,
            "/clocks/{clock_id}",
            json!({ "clock_id": id("Clock") }),
            &["clock_id"],
        ),
        spec("list_slots", "The weekly schedule of the clocks.", false, Get, "/slots", json!({}), &[]),
        spec(
            "list_interruptions",
            "Interruptions, with when they play next.",
            false,
            Get,
            "/interruptions",
            json!({}),
            &[],
        ),
        spec(
            "get_interruption",
            "One interruption.",
            false,
            Get,
            "/interruptions/{interruption_id}",
            json!({ "interruption_id": id("Interruption") }),
            &["interruption_id"],
        ),
        spec(
            "list_missed_interruptions",
            "The last interruptions that did not play, and why.",
            false,
            Get,
            "/interruptions/missed",
            json!({}),
            &[],
        ),
        spec(
            "get_history",
            "What went on air, the most recent first.",
            false,
            Get,
            "/history",
            json!({
                "from": day(),
                "to": day(),
                "kind": choice(&["music", "jingle", "podcast", "ad", "filler", "live"]),
                "per_page": number(1, 500),
                "page": page(),
            }),
            &[],
        ),
        spec(
            "get_audience",
            "Audience over a period (the last 7 days by default): listeners, durations, peaks, countries.",
            false,
            Get,
            "/statistics",
            json!({ "from": day(), "to": day(), "unit": choice(&["day", "week", "month"]) }),
            &[],
        ),
        spec(
            "get_programming_audience",
            "How listeners react to what plays over a period: which tracks and clocks keep them or make them leave.",
            false,
            Get,
            "/statistics/programming",
            json!({ "from": day(), "to": day() }),
            &[],
        ),
        spec(
            "get_live_listeners",
            "Who listens at this moment, without identities.",
            false,
            Get,
            "/statistics/live",
            json!({}),
            &[],
        ),
        spec(
            "update_track",
            "Correct the title, artist, album or genre of a track. Only what is given changes.",
            true,
            Patch,
            "/tracks/{track_id}",
            json!({
                "track_id": id("Track"),
                "title": text("Title"),
                "artist": maybe("string", "Artist"),
                "album": maybe("string", "Album"),
                "genre": maybe("string", "Genre"),
            }),
            &["track_id"],
        ),
        spec(
            "move_tracks",
            "Move tracks to another category. They leave the playlists of their former category: the answer names them.",
            true,
            Put,
            "/library/categories",
            json!({ "track_ids": ids(), "category": category() }),
            &["track_ids", "category"],
        ),
        spec(
            "set_ad_periods",
            "Say when an ad or a podcast may go on air. Replaces all its periods; an empty list means always. A podcast \
             has one period at most, without days nor hours.",
            true,
            Put,
            "/tracks/{track_id}/periods",
            json!({
                "track_id": id("Track of category ad or podcast"),
                "periods": {
                    "type": "array",
                    "items": {
                        "type": "object",
                        "properties": {
                            "starts_on": maybe("string", "YYYY-MM-DD"),
                            "ends_on": maybe("string", "YYYY-MM-DD"),
                            "days": days(),
                            "hours": {
                                "type": "array",
                                "items": {
                                    "type": "object",
                                    "properties": { "starts_at": minute("Minutes since midnight"), "ends_at": minute("Minutes since midnight") },
                                    "required": ["starts_at", "ends_at"],
                                },
                            },
                        },
                    },
                },
            }),
            &["track_id", "periods"],
        ),
        spec("scan_library", "Read the music folder again.", true, Post, "/library/scan", json!({}), &[]),
        spec(
            "create_upload_link",
            "A link that receives audio files into the library, once, within 15 minutes. Send them with curl, then find \
             them with search_tracks (by file name) once get_scan_status says the scan is over.",
            true,
            UploadLink,
            "",
            json!({ "category": category() }),
            &[],
        ),
        spec(
            "create_playlist",
            "Create an empty playlist. Its category never changes (music by default).",
            true,
            Post,
            "/playlists",
            json!({ "name": text("Name"), "category": choice(&["music", "jingle", "podcast", "ad"]) }),
            &["name"],
        ),
        spec(
            "rename_playlist",
            "Rename a playlist.",
            true,
            Patch,
            "/playlists/{playlist_id}",
            json!({ "playlist_id": id("Playlist"), "name": text("Name") }),
            &["playlist_id", "name"],
        ),
        spec(
            "set_playlist_tracks",
            "Replace the whole content of a playlist by these tracks, in this order: also how to remove or reorder.",
            true,
            Put,
            "/playlists/{playlist_id}/tracks",
            json!({ "playlist_id": id("Playlist"), "track_ids": ids() }),
            &["playlist_id", "track_ids"],
        ),
        spec(
            "add_playlist_tracks",
            "Add tracks at the end of a playlist. Those already there stay where they are.",
            true,
            Post,
            "/playlists/{playlist_id}/tracks",
            json!({ "playlist_id": id("Playlist"), "track_ids": ids() }),
            &["playlist_id", "track_ids"],
        ),
        spec("create_clock", "Create a clock.", true, Post, "/clocks", clock.clone(), &["name", "color"]),
        spec(
            "update_clock",
            "Change a clock. Only what is given changes; `steps` is replaced as a whole.",
            true,
            Change,
            "/clocks/{clock_id}",
            with("clock_id", id("Clock"), &clock),
            &["clock_id"],
        ),
        spec(
            "create_slot",
            "Put a clock on air at a time of the week. Slots cannot overlap.",
            true,
            Post,
            "/slots",
            slot.clone(),
            &["clock_id", "days", "starts_at", "ends_at"],
        ),
        spec(
            "update_slot",
            "Change a slot. Only what is given changes.",
            true,
            ChangeSlot,
            "/slots/{slot_id}",
            with("slot_id", id("Slot"), &slot),
            &["slot_id"],
        ),
        spec(
            "preview_interruption",
            "What the next seven days would look like, before creating or changing an interruption.",
            true,
            Post,
            "/interruptions/preview",
            json!({
                "days": interruption["days"],
                "starts_at": interruption["starts_at"],
                "every": interruption["every"],
                "until": interruption["until"],
                "track_id": interruption["track_id"],
                "playlist_id": interruption["playlist_id"],
                "ads": interruption["ads"],
                "max_seconds": interruption["max_seconds"],
            }),
            &["days", "starts_at"],
        ),
        spec(
            "create_interruption",
            "Create an interruption. It plays exactly one of track_id, playlist_id or ads.",
            true,
            Post,
            "/interruptions",
            interruption.clone(),
            &["name", "days", "starts_at"],
        ),
        spec(
            "update_interruption",
            "Change an interruption, or pause it with active=false. Only what is given changes. To change what it plays, \
             set the former source to null.",
            true,
            Change,
            "/interruptions/{interruption_id}",
            with("interruption_id", id("Interruption"), &interruption),
            &["interruption_id"],
        ),
        spec(
            "order_interruptions",
            "Which plays first among interruptions of the same time: give all their ids in order.",
            true,
            Put,
            "/interruptions/order",
            json!({ "ids": ids() }),
            &["ids"],
        ),
    ]
}

pub struct Server {
    router: Option<axum::Router>,
    links: UploadLinks,
}

/// What a tool answers when it cannot do what was asked: the assistant reads why.
type Outcome = Result<Value, String>;

impl Server {
    pub fn new(router: Option<axum::Router>, links: UploadLinks) -> Self {
        Self { router, links }
    }

    /// One call of the API, as the holder of the key that came with the MCP request.
    async fn call(&self, parts: &Parts, method: Method, path: &str, body: Option<&Value>) -> Outcome {
        let router = self.router.clone().ok_or("The server is not ready.")?;
        let key = parts.extensions.get::<ApiKey>().ok_or("No access key.")?;
        let mut request = Request::builder()
            .method(method)
            .uri(format!("/api/key/stations/{}{path}", key.station_id))
            .header(header::ACCEPT, "application/json");
        for name in [header::AUTHORIZATION, header::HOST] {
            if let Some(value) = parts.headers.get(&name) {
                request = request.header(name, value);
            }
        }
        let body = match body {
            Some(body) => {
                request = request.header(header::CONTENT_TYPE, "application/json");
                Body::from(body.to_string())
            }
            None => Body::empty(),
        };
        let mut request = request.body(body).map_err(|error| error.to_string())?;
        if let Some(peer) = parts.extensions.get::<ConnectInfo<SocketAddr>>() {
            request.extensions_mut().insert(*peer);
        }
        let response = router.oneshot(request).await.unwrap_or_else(|never| match never {});
        let status = response.status();
        let bytes = to_bytes(response.into_body(), 32 * 1024 * 1024).await.map_err(|error| error.to_string())?;
        let answer: Value = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
        if status.is_success() {
            return Ok(answer);
        }
        Err(match answer.get("errors") {
            Some(errors) => format!("{status}: {errors}"),
            None => format!("{status}: {}", answer["message"].as_str().unwrap_or("refused")),
        })
    }

    async fn run(&self, spec: &Spec, mut arguments: Map<String, Value>, parts: &Parts) -> Outcome {
        // A misspelt argument would be ignored, and the assistant would believe it was heard.
        if let Some(unknown) = arguments.keys().find(|name| spec.properties.get(name.as_str()).is_none()) {
            return Err(format!("Unknown argument: {unknown}."));
        }
        if let Some(missing) = spec.required.iter().find(|name| !arguments.contains_key(**name)) {
            return Err(format!("Missing argument: {missing}."));
        }
        let path = fill(spec.path, &mut arguments)?;
        match spec.call {
            Call::Get if spec.name == "get_playlist" => {
                let number = |name: &str| arguments.get(name).and_then(Value::as_u64);
                let (offset, limit) = (number("offset").unwrap_or(0), number("limit").unwrap_or(100));
                let mut playlist = self.call(parts, Method::GET, &path, None).await?;
                if let Some(tracks) = playlist["tracks"].as_array() {
                    let total = tracks.len();
                    let page: Vec<_> = tracks.iter().skip(offset as usize).take(limit as usize).map(brief).collect();
                    playlist["tracks"] = page.into();
                    playlist["total"] = total.into();
                }
                Ok(playlist)
            }
            Call::Get => {
                let answer = self.call(parts, Method::GET, &format!("{path}{}", query(&arguments)), None).await?;
                Ok(match (spec.name, answer) {
                    ("search_tracks", mut page) => {
                        if let Some(tracks) = page["data"].as_array() {
                            page["data"] = tracks.iter().map(brief).collect::<Vec<_>>().into();
                        }
                        page
                    }
                    (_, answer) => answer,
                })
            }
            Call::Post => self.call(parts, Method::POST, &path, Some(&arguments.into())).await,
            Call::Put => self.call(parts, Method::PUT, &path, Some(&arguments.into())).await,
            Call::Patch => self.call(parts, Method::PATCH, &path, Some(&arguments.into())).await,
            Call::Change => {
                let current = self.call(parts, Method::GET, &path, None).await?;
                self.call(parts, Method::PUT, &path, Some(&overlay(spec, current, arguments))).await
            }
            Call::ChangeSlot => {
                let slots = self.call(parts, Method::GET, "/slots", None).await?;
                let id = path.rsplit('/').next().and_then(|id| id.parse::<i64>().ok());
                let current = slots.as_array().and_then(|slots| slots.iter().find(|slot| slot["id"].as_i64() == id));
                let current = current.cloned().ok_or("There is no such slot.")?;
                self.call(parts, Method::PUT, &path, Some(&overlay(spec, current, arguments))).await
            }
            Call::UploadLink => self.upload_link(parts, arguments),
        }
    }

    fn upload_link(&self, parts: &Parts, mut arguments: Map<String, Value>) -> Outcome {
        let key = parts.extensions.get::<ApiKey>().ok_or("No access key.")?;
        let category = match arguments.remove("category") {
            Some(category) => serde_json::from_value(category).map_err(|_| "Unknown category.")?,
            None => Category::default(),
        };
        let header = |name: &str| parts.headers.get(name).and_then(|value| value.to_str().ok());
        let host = header("host").ok_or("The request has no host.")?;
        // Behind a proxy that serves HTTPS, it says so.
        let scheme = if header("x-forwarded-proto") == Some("https") { "https" } else { "http" };
        let url = format!("{scheme}://{host}/api/uploads/{}", self.links.open(key.id, category));
        Ok(json!({
            "url": url,
            "expires_in_seconds": LINK_LIFE.as_secs(),
            "example": format!("curl -F 'files[]=@/path/to/file.mp3' -H 'Accept: application/json' '{url}'"),
        }))
    }
}

/// What tells a track apart, without the measures the interface draws with.
fn brief(track: &Value) -> Value {
    let keep = ["id", "path", "category", "title", "artist", "album", "genre", "duration_ms", "missing", "error"];
    Value::Object(keep.iter().filter_map(|&key| Some((key.to_owned(), track.get(key)?.clone()))).collect())
}

/// Replace `{name}` in the path by the argument of that name, which is then spent.
fn fill(path: &str, arguments: &mut Map<String, Value>) -> Result<String, String> {
    let mut parts = Vec::new();
    for part in path.split('/') {
        parts.push(match part.strip_prefix('{').and_then(|part| part.strip_suffix('}')) {
            Some(name) => {
                let value = arguments.remove(name).and_then(|value| value.as_i64());
                value.ok_or_else(|| format!("{name} must be a number."))?.to_string()
            }
            None => part.to_owned(),
        });
    }
    Ok(parts.join("/"))
}

fn query(arguments: &Map<String, Value>) -> String {
    let encode = |text: &str| {
        text.bytes()
            .map(|byte| match byte {
                b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'_' | b'.' => (byte as char).to_string(),
                _ => format!("%{byte:02X}"),
            })
            .collect::<String>()
    };
    let pairs: Vec<_> = arguments
        .iter()
        .filter_map(|(name, value)| match value {
            Value::Null => None,
            Value::String(text) => Some(format!("{name}={}", encode(text))),
            Value::Bool(flag) => Some(format!("{name}={}", u8::from(*flag))),
            other => Some(format!("{name}={}", encode(&other.to_string()))),
        })
        .collect();
    if pairs.is_empty() { String::new() } else { format!("?{}", pairs.join("&")) }
}

/// What it was, with what is given now.
fn overlay(spec: &Spec, current: Value, given: Map<String, Value>) -> Value {
    let mut whole: Map<String, Value> = match current {
        Value::Object(current) => {
            current.into_iter().filter(|(name, _)| spec.properties.get(name.as_str()).is_some()).collect()
        }
        _ => Map::new(),
    };
    whole.extend(given);
    whole.into()
}

fn tool(spec: Spec) -> Tool {
    let schema: JsonObject = match json!({
        "type": "object",
        "properties": spec.properties,
        "required": spec.required,
        "additionalProperties": false,
    }) {
        Value::Object(schema) => schema,
        _ => JsonObject::new(),
    };
    let annotations = ToolAnnotations::new().read_only(!spec.edits).destructive(false).open_world(false);
    Tool::new(spec.name, spec.about, Arc::new(schema)).with_annotations(annotations)
}

fn may_edit(context: &RequestContext<RoleServer>) -> bool {
    let key = context.extensions.get::<Parts>().and_then(|parts| parts.extensions.get::<ApiKey>());
    key.is_some_and(|key| key.access == Access::Edit)
}

impl ServerHandler for Server {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build())
            .with_server_info(Implementation::new("fadrcast", env!("CARGO_PKG_VERSION")))
            .with_instructions(INSTRUCTIONS)
    }

    async fn list_tools(
        &self,
        _: Option<PaginatedRequestParams>,
        context: RequestContext<RoleServer>,
    ) -> Result<ListToolsResult, ErrorData> {
        let edit = may_edit(&context);
        Ok(ListToolsResult::with_all_items(specs().into_iter().filter(|spec| edit || !spec.edits).map(tool).collect()))
    }

    async fn call_tool(
        &self,
        request: CallToolRequestParams,
        context: RequestContext<RoleServer>,
    ) -> Result<CallToolResponse, ErrorData> {
        let edit = may_edit(&context);
        let spec = specs().into_iter().find(|spec| spec.name == request.name && (edit || !spec.edits));
        let spec = spec.ok_or_else(|| ErrorData::invalid_params("Unknown tool.", None))?;
        let parts = context.extensions.get::<Parts>().ok_or_else(|| ErrorData::internal_error("No request.", None))?;
        let result = match self.run(&spec, request.arguments.unwrap_or_default(), parts).await {
            Ok(answer) => CallToolResult::success(vec![ContentBlock::text(answer.to_string())]),
            Err(why) => CallToolResult::error(vec![ContentBlock::text(why)]),
        };
        Ok(result.into())
    }
}
