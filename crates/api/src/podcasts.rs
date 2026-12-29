// SPDX-License-Identifier: AGPL-3.0-only
//! Brings the episodes of podcasts into the library, and takes the old ones away.

use crate::audience::now;
use crate::channels::{Channel, Channels};
use crate::covers;
use crate::fetch::{Answer, Fetcher, NO_ROOM, Version};
use crate::http::playlists::{track_ids, write_tracks};
use crate::library;
use crate::models::{Category, Playlist, Podcast, PodcastEpisode, Station, Track};
use fadrcast_library::{Feed, read_feed};
use fadrcast_schedule::Period;
use laravel::db;
use laravel::model::{create, update};
use laravel::time::ToSpan;
use std::cmp::Reverse;
use std::collections::{HashMap, HashSet};

/// Read a feed that nobody follows yet.
pub async fn read(fetcher: &Fetcher, url: &str) -> Result<Feed, String> {
    match fetcher.document(url, &Version::default()).await? {
        Answer::New(content, _) => parse(content).await,
        Answer::Same => Err("This site does not answer.".into()),
    }
}

async fn parse(content: Vec<u8>) -> Result<Feed, String> {
    let feed = laravel::task::spawn_blocking(move || read_feed(&content)).await;
    match feed {
        Ok(Ok(feed)) => Ok(feed),
        _ => Err("This address does not give the feed of a podcast.".into()),
    }
}

/// Create the playlist of a podcast, under its name or the next free one.
pub async fn create_playlist(station_id: i64, title: &str) -> laravel::Result<Playlist> {
    let title: String = title.chars().take(200).collect();
    let mut name = title.clone();
    let mut copy = 1;
    while Playlist::query()
        .filter(Playlist::station_id.eq(station_id) & Playlist::name.eq(&name))
        .first()
        .await?
        .is_some()
    {
        copy += 1;
        name = format!("{title} ({copy})");
    }
    create!(Playlist { station_id, name, category: Category::Podcast }).await
}

/// Read the feed again, and bring what is missing.
pub async fn update(channels: &Channels, fetcher: &Fetcher, id: i64) -> laravel::Result<()> {
    let Some(mut podcast) = Podcast::find(id).await? else { return Ok(()) };
    let keep = podcast.keep;
    let mut version = podcast.version();
    let read = refresh(fetcher, &mut podcast, &mut version).await?;
    let received = receive(channels, fetcher, &podcast).await?;
    let error = read.and(received).err();
    if let Some(error) = &error {
        tracing::warn!(podcast = podcast.title, error, "podcast not up to date");
    }
    let (now, Version { etag, last_modified }) = (now(), version);
    // Someone may have asked for more episodes meanwhile: it is not over then.
    db::query!(
        "UPDATE podcasts SET checked_at = {now}, error = {error}, etag = {etag}, last_modified = {last_modified}
         WHERE id = {id} AND keep IS {keep}"
    )
    .update()
    .await?;
    Ok(())
}

/// Note what the feed says now.
async fn refresh(
    fetcher: &Fetcher,
    podcast: &mut Podcast,
    version: &mut Version,
) -> laravel::Result<Result<(), String>> {
    let feed = match fetcher.document(&podcast.url, version).await {
        Ok(Answer::New(content, new)) => match parse(content).await {
            Ok(feed) => {
                *version = new;
                feed
            }
            Err(error) => return Ok(Err(error)),
        },
        Ok(Answer::Same) => return Ok(Ok(())),
        Err(error) => return Ok(Err(error)),
    };
    if !feed.title.is_empty() && feed.title != podcast.title {
        update!(podcast { title: shorten(&feed.title, 200) }).await?;
    }
    if feed.image.is_some()
        && feed.image != podcast.image
        && let Some(image) = &feed.image
        && let Some(cover) = cover(fetcher, image).await
    {
        update!(podcast { image: feed.image.clone(), cover }).await?;
    }
    note(podcast, feed).await?;
    Ok(Ok(()))
}

/// Expect the last episodes of a feed, and forget those that are too old to come.
async fn note(podcast: &Podcast, feed: Feed) -> laravel::Result<()> {
    let known = PodcastEpisode::query().filter(PodcastEpisode::podcast_id.eq(podcast.id)).get().await?;
    let known: HashMap<_, _> = known.into_iter().map(|episode| (episode.guid.clone(), episode)).collect();
    let mut dates: Vec<_> = known.values().map(|episode| (episode.published_at, episode.guid.clone())).collect();
    let mut new = Vec::new();
    // Without a date, it is a little older than the one above it.
    let mut above = now() + 1;
    for episode in feed.episodes {
        let known = known.get(&episode.guid).map(|known| known.published_at);
        let published_at = known.or(episode.published_at).unwrap_or(above - 1);
        above = published_at;
        if known.is_none() {
            dates.push((published_at, episode.guid.clone()));
            new.push((published_at, episode));
        }
    }
    if let Some(keep) = podcast.keep {
        dates.sort_by_key(|(at, _)| Reverse(*at));
        dates.truncate(keep as usize);
    }
    let last: HashSet<_> = dates.into_iter().map(|(_, guid)| guid).collect();
    for (published_at, episode) in new.into_iter().filter(|(_, episode)| last.contains(&episode.guid)) {
        let title = if episode.title.is_empty() { &podcast.title } else { &episode.title };
        create!(PodcastEpisode {
            podcast_id: podcast.id,
            title: shorten(title, 255),
            guid: episode.guid,
            url: episode.url,
            published_at,
        })
        .await?;
    }
    for episode in known.into_values().filter(|episode| episode.path.is_none() && !last.contains(&episode.guid)) {
        episode.delete().await?;
    }
    Ok(())
}

/// Bring the files that are expected, the last episode first, then delete those that have had their time.
async fn receive(channels: &Channels, fetcher: &Fetcher, podcast: &Podcast) -> laravel::Result<Result<(), String>> {
    let station = Station::find_or_fail(podcast.station_id).await?;
    let channel = channels.of(&station);
    let episodes = PodcastEpisode::query()
        .filter(PodcastEpisode::podcast_id.eq(podcast.id) & PodcastEpisode::track_id.is_null())
        .order_by(PodcastEpisode::published_at.desc())
        .order_by(PodcastEpisode::id.asc())
        .get()
        .await?;
    let mut answer = Ok(());
    for mut episode in episodes {
        // It may take hours: someone may have changed something, or stopped following it.
        let Some(podcast) = Podcast::find(podcast.id).await? else { return Ok(Ok(())) };
        if PodcastEpisode::find(episode.id).await?.is_none() {
            continue;
        }
        if episode.path.is_none() {
            match download(fetcher, &channel, &podcast, &episode).await {
                Ok(path) => {
                    let id = episode.id;
                    let kept =
                        db::query!("UPDATE podcast_episodes SET path = {path}, error = NULL WHERE id = {id}").update();
                    if kept.await? == 0 {
                        // Nobody wants it any more.
                        let _ = tokio::fs::remove_file(channel.library.media.join(path)).await;
                        continue;
                    }
                    episode.path = Some(path);
                }
                Err(error) => {
                    update!(episode { error: error.clone() }).await?;
                    if error == NO_ROOM {
                        answer = Err(error);
                        break;
                    }
                    continue;
                }
            }
        }
        adopt(&channel, &station, &podcast, &mut episode).await?;
    }
    retire(&channel, podcast).await?;
    Ok(answer)
}

/// Returns the path of the file in the music folder.
async fn download(
    fetcher: &Fetcher,
    channel: &Channel,
    podcast: &Podcast,
    episode: &PodcastEpisode,
) -> Result<String, String> {
    let media = channel.library.media.clone();
    let folder = format!("{}/{}", Category::Podcast.folder(), file_name(&podcast.title, "Podcast"));
    let part = media.join(&folder).join(format!(".podcast-{}.part", podcast.id));
    let Answer::New(received, _) = fetcher.file(&episode.url, &Version::default(), &part).await? else {
        return Err("This site does not answer.".into());
    };
    let day = laravel::time::Timestamp::from_second(episode.published_at).unwrap_or_default().strftime("%Y-%m-%d");
    let name = format!("{day} {}.{}", file_name(&episode.title, "Episode"), received.extension);
    laravel::task::spawn_blocking(move || {
        if !library::is_sound(&received.file.0) {
            return Err("This file cannot be played.".to_owned());
        }
        library::place(&media, &received.file.0, &folder, &name).map_err(|error| {
            tracing::error!(%error, "episode not kept");
            "The server cannot write in its music folder.".to_owned()
        })
    })
    .await
    .unwrap_or_else(|_| Err("This file cannot be played.".into()))
}

/// Give the track of an episode what the feed says about it, and its place in the playlist.
async fn adopt(
    channel: &Channel,
    station: &Station,
    podcast: &Podcast,
    episode: &mut PodcastEpisode,
) -> laravel::Result<()> {
    let Some(path) = episode.path.clone() else { return Ok(()) };
    if !channel.library.media.join(&path).is_file() {
        // Someone deleted it: it does not come back.
        return Ok(());
    }
    let of_path = || Track::query().filter(Track::station_id.eq(station.id) & Track::path.eq(&path)).first();
    let mut track = of_path().await?;
    if track.is_none() {
        channel.library.settle().await;
        track = of_path().await?;
    }
    let Some(mut track) = track else { return Ok(()) };
    let show = shorten(&podcast.title, 255);
    update!(track {
        title: episode.title.clone(),
        artist: show.clone(),
        album: show,
        periods: periods(station, podcast.days, episode.published_at),
        // A scan leaves these texts alone.
        edited: true,
    })
    .await?;
    if track.cover.is_none() && podcast.cover.is_some() {
        update!(track { cover: podcast.cover.clone(), cover_source: "hand" }).await?;
    }
    update!(episode { track_id: track.id }).await?;
    if let Some(playlist) = playlist(podcast).await? {
        enter(&playlist, episode).await?;
    }
    channel.refresh();
    Ok(())
}

async fn playlist(podcast: &Podcast) -> laravel::Result<Option<Playlist>> {
    match podcast.playlist_id {
        Some(id) => Playlist::find(id).await,
        None => Ok(None),
    }
}

/// Put an episode before those that came out after it. The others stay where someone put them.
async fn enter(playlist: &Playlist, episode: &PodcastEpisode) -> laravel::Result<()> {
    let Some(track_id) = episode.track_id else { return Ok(()) };
    let mut ids = track_ids(playlist.id).await?;
    if ids.contains(&track_id) {
        return Ok(());
    }
    let later = PodcastEpisode::query()
        .filter(PodcastEpisode::podcast_id.eq(episode.podcast_id))
        .filter(PodcastEpisode::published_at.gt(episode.published_at))
        .get()
        .await?;
    let later: HashSet<_> = later.into_iter().filter_map(|episode| episode.track_id).collect();
    let place = ids.iter().position(|id| later.contains(id)).unwrap_or(ids.len());
    ids.insert(place, track_id);
    write_tracks(playlist, ids).await
}

/// Put every episode in the new playlist of a podcast, the first one that came out first.
pub async fn fill(podcast: &Podcast, playlist: &Playlist) -> laravel::Result<()> {
    let episodes = PodcastEpisode::query()
        .filter(PodcastEpisode::podcast_id.eq(podcast.id))
        .order_by(PodcastEpisode::published_at.asc())
        .get()
        .await?;
    let ids: Vec<_> = episodes.into_iter().filter_map(|episode| episode.track_id).collect();
    // Someone may have moved one to another category since.
    let mut allowed = Vec::new();
    for id in ids {
        allowed
            .extend(Track::find(id).await?.filter(|track| track.category == Category::Podcast).map(|track| track.id));
    }
    write_tracks(playlist, allowed).await
}

/// Delete the episodes beyond those that stay. Nothing goes before what replaces it is there.
async fn retire(channel: &Channel, podcast: &Podcast) -> laravel::Result<()> {
    let Some(Podcast { keep: Some(keep), .. }) = Podcast::find(podcast.id).await? else { return Ok(()) };
    let episodes = PodcastEpisode::query()
        .filter(PodcastEpisode::podcast_id.eq(podcast.id) & PodcastEpisode::track_id.is_not_null())
        .order_by(PodcastEpisode::published_at.desc())
        .order_by(PodcastEpisode::id.asc())
        .get()
        .await?;
    let mut gone = Vec::new();
    for episode in episodes.into_iter().skip(keep as usize) {
        let Some(id) = episode.track_id else { continue };
        let used =
            db::query!("SELECT COUNT(*) FROM interruptions WHERE {id} IN (track_id, intro_id, outro_id, bed_id)");
        // Someone chose this very one, or made something else of it.
        if used.scalar::<i64>().await?.unwrap_or(0) > 0 {
            continue;
        }
        gone.extend(Track::find(id).await?.filter(|track| track.category == Category::Podcast));
        episode.delete().await?;
    }
    if !gone.is_empty() {
        library::delete(channel.library.media.clone(), gone).await?;
        channel.refresh();
    }
    Ok(())
}

/// When an episode may go on air: until so many days after it came out.
pub fn periods(station: &Station, days: Option<i64>, published_at: i64) -> Vec<Period> {
    let last = days.and_then(|days| station.local(published_at).date().checked_add(days.days()).ok());
    last.map(|day| Period { ends_on: Some(day), ..Period::default() }).into_iter().collect()
}

/// The same for every episode that is already there, whatever someone chose by hand.
pub async fn set_periods(station: &Station, podcast: &Podcast) -> laravel::Result<()> {
    let episodes = PodcastEpisode::query().filter(PodcastEpisode::podcast_id.eq(podcast.id)).get().await?;
    for PodcastEpisode { track_id, published_at, .. } in episodes {
        let Some(id) = track_id else { continue };
        let periods = db::Json(periods(station, podcast.days, published_at));
        db::query!("UPDATE tracks SET periods = {periods} WHERE id = {id} AND category = 'podcast'").update().await?;
    }
    Ok(())
}

/// The image of a podcast. Without it, the podcast is still worth having.
pub async fn cover(fetcher: &Fetcher, url: &str) -> Option<String> {
    let image = match fetcher.document(url, &Version::default()).await {
        Ok(Answer::New(image, _)) => image,
        Ok(Answer::Same) => return None,
        Err(error) => {
            tracing::warn!(url, error, "image of a podcast ignored");
            return None;
        }
    };
    let folder = covers::folder();
    let kept = laravel::task::spawn_blocking(move || covers::keep(&folder, &image)).await.ok()?;
    kept.inspect_err(|error| tracing::warn!(url, %error, "image of a podcast ignored")).ok()
}

pub fn shorten(text: &str, most: usize) -> String {
    text.chars().take(most).collect()
}

/// A title as the name of a file or of a folder, on any system.
pub fn file_name(title: &str, otherwise: &str) -> String {
    let safe = |c: char| if c.is_control() || r#"/\:*?"<>|"#.contains(c) { ' ' } else { c };
    let words: String = title.chars().map(safe).collect();
    let words = words.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut name = words.trim_matches(['.', ' ']);
    // In bytes: a file system counts them.
    while name.len() > 150 {
        name = name[..name.floor_char_boundary(150)].trim_end();
    }
    if name.is_empty() { otherwise.into() } else { name.into() }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::feeds::{Feeds, Job};
    use crate::testing::{PIXEL, Site, editor, sound, station};
    use laravel::testing::prelude::*;

    const DAY: i64 = 86_400;
    /// Monday 5 January 2026 at 10:00, in UTC.
    const START: i64 = 1_767_607_200;

    /// A feed with these episodes, the last one first. Each one has a file of its own.
    fn publish(site: &Site, episodes: std::ops::RangeInclusive<i64>) {
        let mut items = String::new();
        for number in episodes.rev() {
            let date = laravel::time::Timestamp::from_second(START + number * DAY).unwrap();
            let date = date.strftime("%a, %d %b %Y %H:%M:%S +0000");
            items += &format!(
                "<item><title>Part {number}: a/b</title><guid>g{number}</guid><pubDate>{date}</pubDate>
                 <enclosure url=\"{}/{number}.wav\" type=\"audio/wav\"/></item>",
                site.address
            );
            site.put(&format!("/{number}.wav"), "audio/wav", sound(800 + number as u32));
        }
        let feed = format!(
            "<rss><channel><title>Curiosity</title><image><url>{}/image.gif</url></image>{items}</channel></rss>",
            site.address
        );
        site.put("/feed", "application/rss+xml", feed);
        site.put("/image.gif", "image/gif", PIXEL);
    }

    /// Every file of a folder and of those inside it.
    fn files(folder: &std::path::Path) -> usize {
        let entries = std::fs::read_dir(folder).into_iter().flatten().flatten();
        entries.map(|entry| if entry.path().is_dir() { files(&entry.path()) } else { 1 }).sum()
    }

    #[laravel::test(app = crate::testing::create)]
    async fn nothing_stays_of_a_podcast_left_during_a_download(app: Application) -> laravel::Result<()> {
        let editor = editor().await?;
        let station = station().await?;
        let site = Site::open().await;
        publish(&site, 1..=2);
        site.put("/news.wav", "audio/wav", sound(700));
        for (what, page) in [("podcasts", "feed"), ("remote-files", "news.wav")] {
            let url = json!({ "url": format!("{}/{page}", site.address) });
            app.post(format!("/api/stations/1/{what}")).acting_as(&editor).json(url).await.assert_status(201);
        }
        let channels = app.resolve::<Channels>().await;
        let feeds = app.resolve::<Feeds>().await;
        let podcasts = channels.media(&station).join("podcasts");
        let _ = std::fs::remove_dir_all(&podcasts);
        site.delay.store(400, std::sync::atomic::Ordering::Relaxed);
        for (job, file, leave) in [
            (Job::Podcast(1), "/2.wav 200", "podcasts/1?episodes=true"),
            (Job::File(1), "/news.wav 200", "remote-files/1"),
        ] {
            site.requests();
            let leaving = async {
                while !site.asked.lock().unwrap().iter().any(|asked| asked == file) {
                    tokio::time::sleep(std::time::Duration::from_millis(10)).await;
                }
                app.delete(format!("/api/stations/1/{leave}")).acting_as(&editor).await.assert_no_content();
            };
            tokio::join!(feeds.work(&channels, job), leaving);
        }
        assert_eq!(files(&podcasts), 0);
        Ok(())
    }

    async fn titles() -> laravel::Result<Vec<String>> {
        #[derive(db::FromRow)]
        struct Row {
            title: String,
        }
        let rows = db::query!(
            "SELECT title FROM tracks JOIN playlist_tracks ON track_id = tracks.id
             WHERE playlist_id = (SELECT MAX(id) FROM playlists) ORDER BY position"
        );
        Ok(rows.select_as::<Row>().await?.into_iter().map(|row| row.title.replace(": a/b", "")).collect())
    }

    #[laravel::test(app = crate::testing::create)]
    async fn episodes_come_and_go_with_their_feed(app: Application) -> laravel::Result<()> {
        let editor = editor().await?;
        let station = station().await?;
        let site = Site::open().await;
        publish(&site, 1..=4);
        let url = json!({ "url": format!("{}/feed", site.address) });
        app.post("/api/stations/1/podcasts/preview")
            .acting_as(&editor)
            .json(url.clone())
            .await
            .assert_ok()
            .assert_json(
                json!({ "title": "Curiosity", "episodes": 4, "last": [{ "title": "Part 4: a/b" }, {}, {}, {}] }),
            );
        for (path, content) in [("/none", None), ("/page", Some("<html></html>")), ("/empty", Some("<rss></rss>"))] {
            if let Some(content) = content {
                site.put(path, "text/html", content);
            }
            let wrong = json!({ "url": format!("{}{path}", site.address) });
            app.post("/api/stations/1/podcasts").acting_as(&editor).json(wrong).await.assert_invalid(&["url"]);
        }
        let mut new = url.clone();
        new["keep"] = json!(2);
        new["days"] = json!(7);
        app.post("/api/stations/1/podcasts")
            .acting_as(&editor)
            .json(new.clone())
            .await
            .assert_status(201)
            .assert_json(json!({ "title": "Curiosity", "playlist": "Curiosity", "received": 0, "is_busy": true }));
        app.post("/api/stations/1/podcasts").acting_as(&editor).json(new).await.assert_invalid(&["url"]);

        let channels = app.resolve::<Channels>().await;
        let feeds = app.resolve::<Feeds>().await;
        let media = channels.media(&station);
        let _ = std::fs::remove_dir_all(media.join("podcasts/Curiosity"));
        let work = async || {
            db::query!("UPDATE podcasts SET checked_at = NULL").update().await?;
            feeds.work(&channels, Job::Podcast(1)).await;
            Ok::<_, laravel::Error>(())
        };
        work().await?;
        assert_eq!(titles().await?, ["Part 3", "Part 4"]);
        let file = media.join("podcasts/Curiosity/2026-01-09 Part 4 a b.wav");
        assert!(file.is_file());
        let details = app.get("/api/stations/1/podcasts/1").acting_as(&editor).await;
        details.assert_ok().assert_json(json!({
            "received": 2, "expected": 0, "is_busy": false, "error": null, "last_at": START + 4 * DAY,
            "episodes": [{
                "title": "Part 4: a/b",
                "track": {
                    "artist": "Curiosity", "category": "podcast",
                    "periods": [{ "starts_on": null, "ends_on": "2026-01-16", "days": [], "hours": [] }],
                },
            }, {}],
        }));
        assert!(Podcast::find(1).await?.unwrap().cover.is_some());

        // Nothing new: nothing is downloaded again.
        site.requests();
        work().await?;
        assert_eq!(site.requests(), ["/feed 304"]);

        // The oldest one leaves for the new one. What someone deleted does not come back.
        publish(&site, 1..=5);
        work().await?;
        assert_eq!(titles().await?, ["Part 4", "Part 5"]);
        assert_eq!(std::fs::read_dir(media.join("podcasts/Curiosity"))?.count(), 2);
        let last = Track::query().filter(Track::title.eq("Part 5: a/b")).first_or_fail().await?;
        app.delete(format!("/api/stations/1/tracks/{}", last.id)).acting_as(&editor).await.assert_no_content();
        db::query!("UPDATE podcasts SET etag = NULL").update().await?;
        work().await?;
        assert_eq!(titles().await?, ["Part 4"]);

        // A file that does not come is expected again, and says why.
        publish(&site, 1..=6);
        site.remove("/6.wav");
        work().await?;
        app.get("/api/stations/1/podcasts/1").acting_as(&editor).await.assert_json(json!({
            "expected": 1, "error": null,
            "episodes": [{ "track": null, "error": "This site answers with the error 404." }, { "is_deleted": true }, {}],
        }));
        publish(&site, 1..=6);
        work().await?;
        assert_eq!(titles().await?, ["Part 4", "Part 6"]);

        // More of them: those that left come back, each one in its place.
        let all = json!({ "keep": null, "days": null });
        app.put("/api/stations/1/podcasts/1").acting_as(&editor).json(all).await.assert_ok();
        feeds.work(&channels, Job::Podcast(1)).await;
        assert_eq!(titles().await?, ["Part 1", "Part 2", "Part 3", "Part 4", "Part 6"]);
        assert!(Track::query().get().await?.iter().all(|track| track.periods.is_empty()));

        // The site is down: what is there stays.
        site.remove("/feed");
        work().await?;
        let down = app.get("/api/stations/1/podcasts").acting_as(&editor).await;
        down.assert_json(json!([{ "received": 5, "error": "This site answers with the error 404." }]));

        app.delete("/api/stations/1/playlists/1").acting_as(&editor).await.assert_no_content();
        app.post("/api/stations/1/podcasts/1/playlist")
            .acting_as(&editor)
            .await
            .assert_ok()
            .assert_json(json!({ "playlist": "Curiosity" }));
        assert_eq!(titles().await?.len(), 5);
        app.delete("/api/stations/1/podcasts/1?episodes=true").acting_as(&editor).await.assert_no_content();
        assert!(!file.exists() && Track::query().count().await? == 0 && Playlist::query().count().await? == 0);
        Ok(())
    }

    #[test]
    fn titles_make_names_for_files() {
        assert_eq!(file_name(" ../../etc/passwd ", "x"), "etc passwd");
        assert_eq!(file_name("...", "Episode"), "Episode");
        assert!(file_name(&"é".repeat(200), "x").len() <= 150);
    }
}
