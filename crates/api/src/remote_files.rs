// SPDX-License-Identifier: AGPL-3.0-only
//! Brings files from an address into the library, and follows what changes there.

use crate::audience::now;
use crate::channels::{Channel, Channels};
use crate::fetch::{Answer, Downloaded, Fetcher, Version};
use crate::interruptions::Soon;
use crate::library;
use crate::models::{Category, RemoteFile, Station, Track};
use crate::podcasts::file_name;
use fadrcast_library::fingerprint;
use laravel::db;
use laravel::model::update;
use std::time::Duration;

/// A file does not change so many seconds before an interruption that plays it.
const CLOSE: i64 = 30;
/// The longest it waits for the end of what is about to play, in seconds.
const WAIT: i64 = 1800;

/// Look at the address, and take what is new there.
pub async fn update(channels: &Channels, fetcher: &Fetcher, id: i64) -> laravel::Result<()> {
    let Some(remote) = RemoteFile::find(id).await? else { return Ok(()) };
    let station = Station::find_or_fail(remote.station_id).await?;
    let channel = channels.of(&station);
    let track = match remote.track_id {
        Some(id) => Track::find(id).await?,
        None => None,
    };
    let url = remote.url.clone();
    let result = match (&track, &remote.path) {
        (Some(track), _) => follow(&channel, fetcher, &remote, track).await?,
        // The server stopped before the end.
        (None, Some(_)) => Ok(None),
        (None, None) => receive(&channel, fetcher, &remote).await?,
    };
    if track.is_none() {
        adopt(&channel, id).await?;
    }
    let now = now();
    let query = match result {
        Ok(Some(Version { etag, last_modified })) => db::query!(
            "UPDATE remote_files SET checked_at = {now}, error = NULL, etag = {etag}, last_modified = {last_modified}
             WHERE id = {id} AND url = {url}"
        ),
        Ok(None) => {
            db::query!("UPDATE remote_files SET checked_at = {now}, error = NULL WHERE id = {id} AND url = {url}")
        }
        Err(error) => {
            tracing::warn!(url, error, "file not up to date");
            db::query!("UPDATE remote_files SET checked_at = {now}, error = {error} WHERE id = {id} AND url = {url}")
        }
    };
    query.update().await?;
    Ok(())
}

/// Where a file waits until it is complete and checked.
fn part(channel: &Channel, folder: &str, id: i64) -> std::path::PathBuf {
    channel.library.media.join(folder).join(format!(".remote-{id}.part"))
}

type Outcome = laravel::Result<Result<Option<Version>, String>>;

/// The first time.
async fn receive(channel: &Channel, fetcher: &Fetcher, remote: &RemoteFile) -> Outcome {
    let folder = Category::Podcast.folder();
    let part = part(channel, folder, remote.id);
    let (received, version) = match fetcher.file(&remote.url, &Version::default(), &part).await {
        Ok(Answer::New(received, version)) => (received, version),
        Ok(Answer::Same) => return Ok(Ok(None)),
        Err(error) => return Ok(Err(error)),
    };
    let named = remote.url.split(['?', '#']).next().and_then(|path| path.rsplit('/').next()).unwrap_or_default();
    let named = named.rsplit_once('.').map_or(named, |(stem, _)| stem);
    let title = remote.title.clone().unwrap_or_else(|| named.to_owned());
    let name = format!("{}.{}", file_name(&title, "Chronique"), received.extension);
    let media = channel.library.media.clone();
    let placed = laravel::task::spawn_blocking(move || {
        let Downloaded { file, .. } = received;
        library::is_sound(&file.0).then(|| library::place(&media, &file.0, folder, &name))
    })
    .await?;
    let Some(path) = placed else { return Ok(Err("This file cannot be played.".into())) };
    let (id, now, path) = (remote.id, now(), path?);
    let file = channel.library.media.join(&path);
    let kept = db::query!("UPDATE remote_files SET path = {path}, changed_at = {now} WHERE id = {id}").update();
    if kept.await? == 0 {
        // Nobody wants it any more.
        let _ = tokio::fs::remove_file(file).await;
    }
    Ok(Ok(Some(version)))
}

/// Give its track what someone said about it.
async fn adopt(channel: &Channel, id: i64) -> laravel::Result<()> {
    // Someone may have changed it meanwhile.
    let Some(mut remote) = RemoteFile::find(id).await? else { return Ok(()) };
    let Some(path) = remote.path.clone() else { return Ok(()) };
    channel.library.settle().await;
    let track = Track::query().filter(Track::station_id.eq(remote.station_id) & Track::path.eq(&path)).first().await?;
    let Some(mut track) = track else {
        // The file is gone: there is nothing left to follow.
        remote.delete().await?;
        return Ok(());
    };
    if let Some(title) = remote.title.clone() {
        update!(track { title, edited: true }).await?;
    }
    update!(track { periods: remote.periods.0.clone() }).await?;
    update!(remote { track_id: track.id }).await?;
    channel.refresh();
    Ok(())
}

/// Take the new version, if there is one and it can be played. Until then, the one we have stays.
async fn follow(channel: &Channel, fetcher: &Fetcher, remote: &RemoteFile, track: &Track) -> Outcome {
    let file = channel.library.media.join(&track.path);
    let known = if file.is_file() { remote.version() } else { Version::default() };
    let folder = track.path.rsplit_once('/').map_or("", |(folder, _)| folder);
    let (received, version) = match fetcher.file(&remote.url, &known, &part(channel, folder, remote.id)).await {
        Ok(Answer::New(received, version)) => (received.file, version),
        Ok(Answer::Same) => return Ok(Ok(None)),
        Err(error) => return Ok(Err(error)),
    };
    let before = track.fingerprint.clone();
    let is_missing = !file.is_file();
    let checked = laravel::task::spawn_blocking(move || {
        // Many sites do not say whether a file changed.
        if !is_missing && fingerprint(&received.0).is_ok_and(|print| print == before) {
            return Ok(None);
        }
        if !library::is_sound(&received.0) {
            return Err("This file cannot be played.".to_owned());
        }
        Ok(Some(received))
    });
    let received = match checked.await? {
        Ok(Some(received)) => received,
        Ok(None) => return Ok(Ok(Some(version))),
        Err(error) => return Ok(Err(error)),
    };
    wait_for_quiet(channel, track.id).await?;
    let Some(mut track) = Track::find(track.id).await? else { return Ok(Ok(None)) };
    let to = channel.library.media.join(&track.path);
    laravel::task::spawn_blocking(move || {
        // What is playing the former one reads it to its end.
        std::fs::rename(&received.0, to)
    })
    .await??;
    // The same size in the same second would look like the same file.
    update!(track { modified_at: 0 }).await?;
    channel.library.settle().await;
    let (id, now) = (remote.id, now());
    db::query!("UPDATE remote_files SET changed_at = {now} WHERE id = {id}").update().await?;
    channel.refresh();
    tracing::info!(title = track.title, "new version of a file");
    Ok(Ok(Some(version)))
}

/// The engine was told how long a track lasts and where it ends: its file must not change between that and the air.
async fn wait_for_quiet(channel: &Channel, track_id: i64) -> laravel::Result<()> {
    let until = now() + WAIT;
    while now() < until {
        let is_close = Soon::load(Some(channel.station_id), CLOSE).await?.track(track_id).await?.is_some();
        if !is_close && !channel.autodj.holds(track_id) {
            break;
        }
        tokio::time::sleep(Duration::from_secs(5)).await;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::feeds::{Feeds, Job};
    use crate::testing::{Site, editor, sound, station};
    use laravel::testing::prelude::*;

    #[laravel::test(app = crate::testing::create)]
    async fn a_file_follows_its_address(app: Application) -> laravel::Result<()> {
        let editor = editor().await?;
        let station = station().await?;
        let site = Site::open().await;
        site.put("/news.wav", "audio/wav", sound(8000));
        site.put("/page.mp3", "text/html", "<html></html>");
        let url = format!("{}/news.wav", site.address);
        let post = |body| app.post("/api/stations/1/remote-files").acting_as(&editor).json(body);
        post(json!({ "url": format!("{}/page.mp3", site.address) })).await.assert_invalid(&["url"]);
        post(json!({ "url": url, "every": 1 })).await.assert_invalid(&["every"]);
        post(json!({ "url": url, "starts_on": "2026-02-01", "ends_on": "2026-01-01" }))
            .await
            .assert_invalid(&["ends_on"]);
        post(json!({ "url": url, "title": "The news", "every": 5, "ends_on": "2030-01-01" }))
            .await
            .assert_status(201)
            .assert_json(json!({ "id": 1, "track_id": null, "is_busy": true }));

        let channels = app.resolve::<Channels>().await;
        let feeds = app.resolve::<Feeds>().await;
        let file = channels.media(&station).join("podcasts/The news.wav");
        let _ = std::fs::remove_file(&file);
        let track = async || Track::query().first_or_fail().await;
        feeds.work(&channels, Job::File(1)).await;
        let first = track().await?;
        assert_eq!((first.title.as_str(), first.category, first.duration_ms), ("The news", Category::Podcast, 1000));
        assert_eq!(first.periods[0].ends_on, Some("2030-01-01".parse().unwrap()));
        let list = app.get("/api/stations/1/remote-files").acting_as(&editor).await;
        list.assert_json(json!([{ "track_id": first.id, "error": null, "is_busy": false }]));

        site.requests();
        feeds.work(&channels, Job::File(1)).await;
        assert_eq!(site.requests(), ["/news.wav 304"]);

        // The same track, with another content.
        site.put("/news.wav", "audio/wav", sound(16000));
        feeds.work(&channels, Job::File(1)).await;
        let second = track().await?;
        assert_eq!((second.id, second.title.as_str(), second.duration_ms), (first.id, "The news", 2000));
        assert_eq!(Track::query().count().await?, 1);

        // What cannot be played does not take its place, nor a page of the site.
        for (kind, content) in [("audio/wav", "broken"), ("text/html", "<html>")] {
            site.put("/news.wav", kind, content);
            feeds.work(&channels, Job::File(1)).await;
            assert!(RemoteFile::find(1).await?.unwrap().error.is_some());
            assert_eq!(std::fs::read(&file)?, sound(16000));
        }
        site.put("/news.wav", "audio/wav", sound(4000));
        feeds.work(&channels, Job::File(1)).await;
        assert_eq!((track().await?.duration_ms, RemoteFile::find(1).await?.unwrap().error), (500, None));

        app.delete(format!("/api/stations/1/tracks/{}", first.id)).acting_as(&editor).await.assert_no_content();
        assert!(RemoteFile::find(1).await?.is_none() && !file.exists());
        Ok(())
    }
}
