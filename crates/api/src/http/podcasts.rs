// SPDX-License-Identifier: AGPL-3.0-only
//! Podcasts whose episodes come from a feed.

use crate::channels::Channels;
use crate::feeds::{Feeds, Job};
use crate::models::{Playlist, Podcast, PodcastEpisode, Station, Track};
use crate::podcasts::{self, shorten};
use fadrcast_library::Feed;
use laravel::db;
use laravel::http::{Created, NoContent};
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::validation::invalid;
use serde::Serialize;
use std::collections::HashMap;

/// More than a station needs.
const MAX_PODCASTS: u64 = 100;
/// Episodes shown before someone follows a podcast.
const SHOWN: usize = 5;

#[laravel::input]
#[validate(authenticated)]
pub struct Address {
    #[validate(required, max_length(2000))]
    url: String,
}

#[laravel::input]
#[validate(authenticated)]
pub struct NewPodcast {
    #[validate(required, max_length(2000))]
    url: String,
    /// Nothing: every episode.
    #[validate(between(1, 500))]
    keep: Option<i64>,
    /// Nothing: no limit.
    #[validate(between(1, 3650))]
    days: Option<i64>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct EditPodcast {
    #[validate(between(1, 500))]
    keep: Option<i64>,
    #[validate(between(1, 3650))]
    days: Option<i64>,
}

#[laravel::query]
pub struct Leaving {
    /// Whether its files and its playlist go too.
    #[default]
    episodes: bool,
}

/// What a feed says, before anyone follows it.
#[derive(Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "api.ts"))]
pub struct PodcastPreview {
    url: String,
    title: String,
    image: Option<String>,
    /// How many episodes the feed has.
    episodes: usize,
    /// The first ones of the feed.
    last: Vec<PreviewEpisode>,
}

#[derive(Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "api.ts"))]
pub struct PreviewEpisode {
    title: String,
    published_at: Option<i64>,
}

#[derive(Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "api.ts"))]
pub struct PodcastSummary {
    #[serde(flatten)]
    podcast: Podcast,
    /// Name of its playlist.
    playlist: Option<String>,
    /// Episodes in the library.
    received: i64,
    /// Those that are still to come.
    expected: i64,
    /// When the last one in the library came out.
    last_at: Option<i64>,
    /// Whether it is being read now.
    is_busy: bool,
}

#[derive(Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "api.ts"))]
pub struct PodcastDetails {
    #[serde(flatten)]
    summary: PodcastSummary,
    /// The last one first.
    episodes: Vec<EpisodeLine>,
}

#[derive(Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "api.ts"))]
pub struct EpisodeLine {
    id: i64,
    title: String,
    published_at: i64,
    /// Nothing before its file arrives.
    track: Option<Track>,
    /// Someone deleted its file: it does not come back.
    is_deleted: bool,
    /// Why its file could not be read the last time.
    error: Option<String>,
}

pub async fn index(feeds: Inject<Feeds>, station: Station) -> laravel::Result<Json<Vec<PodcastSummary>>> {
    let podcasts = Podcast::query()
        .filter(Podcast::station_id.eq(station.id))
        .order_by(db::raw!("title COLLATE NOCASE"))
        .get()
        .await?;
    let mut summaries = Vec::new();
    for podcast in podcasts {
        summaries.push(summary(&feeds, podcast).await?);
    }
    Ok(Json(summaries))
}

async fn summary(feeds: &Feeds, podcast: Podcast) -> laravel::Result<PodcastSummary> {
    #[derive(db::FromRow)]
    struct Row {
        received: i64,
        expected: i64,
        last_at: Option<i64>,
    }
    let id = podcast.id;
    let row = db::query!(
        "SELECT COUNT(track_id) AS received, COUNT(*) FILTER (WHERE path IS NULL) AS expected,
         MAX(published_at) FILTER (WHERE track_id IS NOT NULL) AS last_at
         FROM podcast_episodes WHERE podcast_id = {id}"
    )
    .select_as::<Row>()
    .await?
    .pop();
    let Row { received, expected, last_at } = row.unwrap_or(Row { received: 0, expected: 0, last_at: None });
    let playlist = match podcast.playlist_id {
        Some(id) => Playlist::find(id).await?.map(|playlist| playlist.name),
        None => None,
    };
    // Something may have been asked and not started yet.
    let is_busy = podcast.checked_at.is_none() || feeds.is_busy(Job::Podcast(id));
    Ok(PodcastSummary { podcast, playlist, received, expected, last_at, is_busy })
}

async fn read(feeds: &Feeds, url: &str) -> laravel::Result<(String, Feed)> {
    let address = match feeds.fetcher.address(url) {
        Ok(address) => address,
        Err(error) => invalid!(url => error),
    };
    match podcasts::read(&feeds.fetcher, &address).await {
        Ok(feed) if feed.episodes.is_empty() => invalid!(url => "This feed has no episode to listen to."),
        Ok(feed) => Ok((address, feed)),
        Err(error) => invalid!(url => error),
    }
}

pub async fn preview(
    feeds: Inject<Feeds>,
    _station: Station,
    Valid(input): Valid<Address>,
) -> laravel::Result<Json<PodcastPreview>> {
    let (url, feed) = read(&feeds, &input.url).await?;
    let episodes = feed.episodes.len();
    let last = feed.episodes.into_iter().take(SHOWN);
    let last =
        last.map(|episode| PreviewEpisode { title: episode.title, published_at: episode.published_at }).collect();
    Ok(Json(PodcastPreview { url, title: feed.title, image: feed.image, episodes, last }))
}

/// Follow a podcast: its episodes arrive in the background, in a playlist of their own.
pub async fn store(
    feeds: Inject<Feeds>,
    station: Station,
    Valid(input): Valid<NewPodcast>,
) -> laravel::Result<Created<PodcastSummary>> {
    let mine = || Podcast::query().filter(Podcast::station_id.eq(station.id));
    if mine().count().await? >= MAX_PODCASTS {
        return Err(laravel::abort_with(409, "This station follows all the podcasts it can: delete one first."));
    }
    let (url, feed) = read(&feeds, &input.url).await?;
    if mine().filter(Podcast::url.eq(&url)).first().await?.is_some() {
        invalid!(url => "This station already follows this podcast.");
    }
    let title = if feed.title.is_empty() { "Podcast".into() } else { shorten(&feed.title, 200) };
    let playlist = podcasts::create_playlist(station.id, &title).await?;
    let podcast = create!(Podcast {
        station_id: station.id,
        playlist_id: playlist.id,
        url,
        title,
        keep: input.keep,
        days: input.days,
    })
    .await?;
    feeds.wake();
    Ok(Created(summary(&feeds, podcast).await?))
}

pub async fn show(feeds: Inject<Feeds>, podcast: Podcast) -> laravel::Result<Json<PodcastDetails>> {
    let id = podcast.id;
    let episodes = PodcastEpisode::query()
        .filter(PodcastEpisode::podcast_id.eq(id))
        .order_by(PodcastEpisode::published_at.desc())
        .order_by(PodcastEpisode::id.asc())
        .get()
        .await?;
    let tracks =
        db::query!("SELECT tracks.* FROM tracks JOIN podcast_episodes ON track_id = tracks.id WHERE podcast_id = {id}")
            .select_as::<Track>()
            .await?;
    let mut tracks: HashMap<_, _> = tracks.into_iter().map(|track| (track.id, track)).collect();
    let line = |episode: PodcastEpisode| EpisodeLine {
        id: episode.id,
        title: episode.title,
        published_at: episode.published_at,
        is_deleted: episode.path.is_some() && episode.track_id.is_none(),
        track: episode.track_id.and_then(|id| tracks.remove(&id)),
        error: episode.error,
    };
    let episodes = episodes.into_iter().map(line).collect();
    Ok(Json(PodcastDetails { summary: summary(&feeds, podcast).await?, episodes }))
}

pub async fn update(
    channels: Inject<Channels>,
    feeds: Inject<Feeds>,
    station: Station,
    mut podcast: Podcast,
    Valid(input): Valid<EditPodcast>,
) -> laravel::Result<Json<PodcastDetails>> {
    let before = (podcast.keep, podcast.days);
    update!(podcast { keep: input.keep, days: input.days }).await?;
    if before.1 != podcast.days {
        podcasts::set_periods(&station, &podcast).await?;
        channels.of(&station).refresh();
    }
    if before.0 != podcast.keep {
        // The whole feed again: the episodes to add are not known.
        update!(podcast { etag: None::<String>, last_modified: None::<String>, checked_at: None::<i64> }).await?;
        feeds.wake();
    }
    show(feeds, podcast).await
}

/// Read the feed now.
pub async fn check(feeds: Inject<Feeds>, mut podcast: Podcast) -> laravel::Result<Json<PodcastDetails>> {
    update!(podcast { checked_at: None::<i64> }).await?;
    feeds.wake();
    show(feeds, podcast).await
}

/// Give back a playlist to a podcast that lost its own.
pub async fn restore_playlist(
    channels: Inject<Channels>,
    feeds: Inject<Feeds>,
    station: Station,
    mut podcast: Podcast,
) -> laravel::Result<Json<PodcastDetails>> {
    if podcast.playlist_id.is_none() {
        let playlist = podcasts::create_playlist(station.id, &podcast.title).await?;
        podcasts::fill(&podcast, &playlist).await?;
        update!(podcast { playlist_id: playlist.id }).await?;
        channels.of(&station).refresh();
    }
    show(feeds, podcast).await
}

/// Stop following a podcast. Its episodes and its playlist stay, unless someone wants them gone.
pub async fn destroy(
    channels: Inject<Channels>,
    station: Station,
    podcast: Podcast,
    Query(leaving): Query<Leaving>,
) -> laravel::Result<NoContent> {
    let (id, playlist_id) = (podcast.id, podcast.playlist_id);
    let tracks = db::query!(
        "SELECT tracks.* FROM tracks JOIN podcast_episodes ON track_id = tracks.id
         WHERE podcast_id = {id} AND category = 'podcast'"
    )
    .select_as::<Track>()
    .await?;
    podcast.delete().await?;
    if !leaving.episodes {
        return Ok(NoContent);
    }
    if let Some(id) = playlist_id
        && let Some(playlist) = Playlist::find(id).await?
    {
        playlist.delete().await?;
    }
    super::library::remove(&channels, &station, tracks).await
}
