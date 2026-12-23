// SPDX-License-Identifier: AGPL-3.0-only
//! Chooses what goes on air: the schedule, playlists and jingles, one track ahead.

use crate::audience::now;
use crate::http::now::Next;
use crate::models::{Category, Dj, Playlist, PlaylistMode, Point, Slot, Station, Track};
use fadrcast_engine::{Item, Mix, Program};
use fadrcast_schedule::{Candidate, Period, is_open, shuffle};
use laravel::db;
use laravel::model::update;
use std::path::PathBuf;
use std::sync::Mutex;
use tokio::sync::{mpsc, oneshot};

/// Files that vanished to skip before giving up.
const MAX_MISSING: usize = 50;

/// What the engine and the API ask to the task that holds the program.
pub enum Request {
    Next(oneshot::Sender<Option<Item>>),
    Live {
        user: String,
        password: String,
        answer: oneshot::Sender<bool>,
    },
    /// A playlist, the schedule or a setting changed.
    Refresh,
}

/// The engine calls it from its own tasks, where the database is out of reach: it passes messages.
pub struct AutoDj {
    outbox: mpsc::Sender<Request>,
    pub inbox: tokio::sync::Mutex<mpsc::Receiver<Request>>,
    /// The last person allowed to go live.
    pub dj: Mutex<Option<Dj>>,
    /// What comes after the item on air.
    planned: Mutex<Option<Next>>,
}

impl Default for AutoDj {
    fn default() -> Self {
        let (outbox, inbox) = mpsc::channel(32);
        Self { outbox, inbox: inbox.into(), dj: Mutex::default(), planned: Mutex::default() }
    }
}

impl AutoDj {
    /// Take a change into account from the next track on.
    pub fn refresh(&self) {
        // When the queue is full, nobody is on air or a refresh is already waiting.
        let _ = self.outbox.try_send(Request::Refresh);
    }

    pub fn planned(&self) -> Option<Next> {
        self.planned.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).clone()
    }

    pub fn set_planned(&self, item: Option<&Item>) {
        let next =
            item.map(|item| Next { title: item.title.clone(), artist: item.artist.clone(), kind: item.kind.as_str() });
        *self.planned.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = next;
    }
}

#[async_trait::async_trait]
impl Program for AutoDj {
    async fn next(&self) -> Option<Item> {
        let (answer, item) = oneshot::channel();
        self.outbox.send(Request::Next(answer)).await.ok()?;
        item.await.ok()?
    }

    async fn authorize_live(&self, user: &str, password: &str) -> bool {
        let (answer, allowed) = oneshot::channel();
        let request = Request::Live { user: user.into(), password: password.into(), answer };
        self.outbox.send(request).await.is_ok() && allowed.await.unwrap_or(false)
    }
}

/// Where the program is, once everything chosen so far has played.
#[derive(Debug, Clone, Default)]
struct Progress {
    /// End of what is on air.
    ends_at: i64,
    last_artist: Option<String>,
    tracks_since_jingle: i64,
    last_jingle_at: Option<i64>,
    /// How the last one ends. Unknown at first, and after a silence.
    ending: Option<Ending>,
}

/// What the end of an item asks to the one that follows, in seconds.
#[derive(Debug, Clone)]
struct Ending {
    is_music: bool,
    /// From the point where the next track starts to the end.
    overlap: Option<f64>,
    by_hand: bool,
    crossfade: f64,
}

impl Ending {
    fn of(track: &Track, station: &Station) -> Self {
        let points = track.points.within(track.duration_ms);
        let end = points.end.unwrap_or(track.duration_ms);
        Self {
            is_music: track.category == Category::Music,
            overlap: points.next.map(|next| (end - next) as f64 / 1000.),
            by_hand: track.points_by_hand.contains(&Point::Next),
            // A short track is not made of transitions only.
            crossfade: station.crossfade.min(track.played_ms() as f64 / 3000.),
        }
    }

    /// The longest time something may play over it.
    fn tail(&self) -> f64 {
        self.overlap.unwrap_or(if self.is_music { self.crossfade } else { 0. })
    }

    /// How an item that ends like `next`, `seconds` long, starts over this one.
    fn mix(&self, next: &Self, seconds: f64) -> Mix {
        let both_music = self.is_music && next.is_music;
        let mix = match self.overlap {
            // A suggestion is made for music. Someone who chose the point heard what they wanted.
            Some(seconds) if self.by_hand || both_music => Mix { seconds, fade_in: false },
            _ if both_music => Mix { seconds: self.crossfade.min(next.crossfade), fade_in: true },
            _ => Mix::default(),
        };
        // Three tracks never play together.
        Mix { seconds: mix.seconds.min(seconds - next.tail()).max(0.), ..mix }
    }
}

/// The track prepared in advance, and what is needed to change our mind.
struct Planned {
    track_id: i64,
    seconds: i64,
    chosen_before: Option<i64>,
    playlist: Option<Playlist>,
    /// The playlist the schedule asked for at that time.
    scheduled: Option<i64>,
    before: Progress,
}

pub struct Planner {
    station_id: i64,
    media: PathBuf,
    progress: Progress,
    planned: Option<Planned>,
}

impl Planner {
    pub fn new(station_id: i64, media: PathBuf) -> Self {
        Self { station_id, media, progress: Progress::default(), planned: None }
    }

    /// Choose the next item. The engine asks as soon as the previous one goes on air.
    pub async fn next(&mut self) -> laravel::Result<Option<Item>> {
        let now = now();
        if let Some(on_air) = self.planned.take() {
            self.progress.ends_at = now + on_air.seconds;
        }
        let starts_at = self.progress.ends_at.max(now);
        let station = Station::find_or_fail(self.station_id).await?;
        let last_jingle_at = *self.progress.last_jingle_at.get_or_insert(starts_at);

        let jingle_is_due = station.jingle_rule().is_due(self.progress.tracks_since_jingle, starts_at - last_jingle_at);
        if jingle_is_due
            && let Some(jingles) = find_playlist(station.jingle_playlist_id).await?
            && let Some(track) = self.choose(&station, Some(&jingles), starts_at).await?
        {
            let scheduled = scheduled_playlist(&station, starts_at).await?;
            return self.plan(&station, track, Some(jingles), scheduled, starts_at, true).await.map(Some);
        }

        let scheduled = scheduled_playlist(&station, starts_at).await?;
        // An empty playlist leaves the air to the default one, then to the whole library.
        for playlist in [scheduled, station.playlist_id] {
            if let Some(playlist) = find_playlist(playlist).await?
                && let Some(track) = self.choose(&station, Some(&playlist), starts_at).await?
            {
                return self.plan(&station, track, Some(playlist), scheduled, starts_at, false).await.map(Some);
            }
        }
        match self.choose(&station, None, starts_at).await? {
            Some(track) => self.plan(&station, track, None, scheduled, starts_at, false).await.map(Some),
            None => {
                // Any file plays meanwhile.
                self.progress.ending = None;
                Ok(None)
            }
        }
    }

    /// Forget the track prepared in advance, as if it had never been chosen.
    pub async fn forget_planned(&mut self) -> laravel::Result<()> {
        let Some(planned) = self.planned.take() else { return Ok(()) };
        self.progress = planned.before;
        let (track_id, chosen_before) = (planned.track_id, planned.chosen_before);
        db::query!("UPDATE tracks SET chosen_at = {chosen_before} WHERE id = {track_id}").update().await?;
        if let Some(playlist) = planned.playlist {
            let (id, cursor) = (playlist.id, playlist.cursor);
            db::query!("UPDATE playlists SET cursor = {cursor} WHERE id = {id}").update().await?;
        }
        Ok(())
    }

    /// Start afresh: the engine stopped.
    pub async fn reset(&mut self) -> laravel::Result<()> {
        self.forget_planned().await?;
        self.progress.ends_at = 0;
        self.progress.ending = None;
        Ok(())
    }

    /// During a live, the prepared track waits: whether the schedule moved on since it was chosen.
    pub async fn is_outdated(&mut self) -> laravel::Result<bool> {
        let Some(planned) = &mut self.planned else { return Ok(false) };
        planned.before.ends_at = now();
        Ok(scheduled_playlist(&Station::find_or_fail(self.station_id).await?, now()).await? != planned.scheduled)
    }

    async fn choose(&self, station: &Station, playlist: Option<&Playlist>, at: i64) -> laravel::Result<Option<Track>> {
        let mut candidates = candidates(station, playlist, at).await?;
        for _ in 0..MAX_MISSING {
            let id = match playlist {
                Some(Playlist { mode: PlaylistMode::Sequential, cursor, .. }) => {
                    // After the last one chosen, then from the beginning.
                    let next = candidates.iter().find(|(position, _)| position > cursor).or(candidates.first());
                    next.map(|(_, track)| track.track_id)
                }
                _ => {
                    let tracks = candidates.iter().map(|(_, track)| track.clone()).collect();
                    shuffle(tracks, self.progress.last_artist.as_deref(), fastrand::u64(..))
                }
            };
            let Some(id) = id else { return Ok(None) };
            candidates.retain(|(_, track)| track.track_id != id);
            let Some(mut track) = Track::find(id).await? else { continue };
            if self.media.join(&track.path).is_file() {
                return Ok(Some(track));
            }
            tracing::warn!(path = track.path, "track skipped: its file is gone");
            update!(track { missing: true }).await?;
        }
        Ok(None)
    }

    async fn plan(
        &mut self,
        station: &Station,
        mut track: Track,
        playlist: Option<Playlist>,
        scheduled: Option<i64>,
        starts_at: i64,
        is_jingle: bool,
    ) -> laravel::Result<Item> {
        let (track_id, playlist_id) = (track.id, playlist.as_ref().map(|playlist| playlist.id));
        let before = self.progress.clone();
        let chosen_before = track.chosen_at;
        let recorded = match update!(track { chosen_at: now() }).await {
            Ok(_) => true,
            // In order, it would repeat this track for ever: any file is better.
            Err(error) if playlist.as_ref().is_some_and(|playlist| playlist.mode == PlaylistMode::Sequential) => {
                return Err(error);
            }
            // On a full disk, the program goes on without its memory.
            Err(error) => {
                tracing::error!(%error, "the choice of a track is not recorded");
                false
            }
        };
        if let Some(id) = playlist_id.filter(|_| recorded) {
            db::query!(
                "UPDATE playlists SET cursor =
                 (SELECT position FROM playlist_tracks WHERE playlist_id = {id} AND track_id = {track_id})
                 WHERE id = {id}"
            )
            .update()
            .await?;
        }
        if is_jingle {
            self.progress.tracks_since_jingle = 0;
            self.progress.last_jingle_at = Some(starts_at);
        } else {
            self.progress.tracks_since_jingle += 1;
            self.progress.last_artist = track.artist.clone();
        }
        let points = track.points.within(track.duration_ms);
        let seconds = track.played_ms() as f64 / 1000.;
        let ending = Ending::of(&track, station);
        let mix = before.ending.as_ref().map_or_else(Mix::default, |last| last.mix(&ending, seconds));
        let tail = ending.tail();
        self.progress.ending = Some(ending);
        // The next one starts before the end of this one.
        let lasts = (seconds - tail).round() as i64;
        self.planned = Some(Planned { track_id, seconds: lasts, chosen_before, playlist, scheduled, before });
        Ok(Item {
            path: self.media.join(&track.path),
            track_id,
            playlist_id,
            kind: track.category.kind(),
            title: track.title.clone(),
            artist: track.artist.clone(),
            gain: track.gain(station),
            starts_at: points.start.unwrap_or(0) as f64 / 1000.,
            ends_at: points.end.map(|end| end as f64 / 1000.),
            tail,
            mix,
        })
    }
}

async fn find_playlist(id: Option<i64>) -> laravel::Result<Option<Playlist>> {
    match id {
        Some(id) => Playlist::find(id).await,
        None => Ok(None),
    }
}

async fn scheduled_playlist(station: &Station, at: i64) -> laravel::Result<Option<i64>> {
    Ok(Slot::at(station.id, station.local_minute(at)).await?.map(|slot| slot.playlist_id).or(station.playlist_id))
}

/// What may start at this time in a playlist, or else in the music of the station, with its position.
async fn candidates(station: &Station, playlist: Option<&Playlist>, at: i64) -> laravel::Result<Vec<(i64, Candidate)>> {
    #[derive(db::FromRow)]
    struct Row {
        id: i64,
        position: i64,
        artist: Option<String>,
        chosen_at: Option<i64>,
        category: Category,
        periods: db::Json<Vec<Period>>,
    }
    let query = match playlist {
        Some(playlist) => {
            let id = playlist.id;
            db::query!(
                "SELECT tracks.id, position, artist, chosen_at, category, periods FROM tracks
                 JOIN playlist_tracks ON track_id = tracks.id AND playlist_id = {id}
                 WHERE NOT missing AND error IS NULL ORDER BY position"
            )
        }
        None => {
            let (id, music) = (station.id, Category::Music);
            db::query!(
                "SELECT id, 0 AS position, artist, chosen_at, category, periods FROM tracks
                 WHERE station_id = {id} AND category = {music} AND NOT missing AND error IS NULL"
            )
        }
    };
    let at = station.local(at);
    let rows = query.select_as::<Row>().await?;
    let allowed = rows.into_iter().filter(|row| row.category != Category::Ad || is_open(&row.periods, at));
    let candidate = |row: Row| Candidate { track_id: row.id, artist: row.artist, chosen_at: row.chosen_at };
    Ok(allowed.map(|row| (row.position, candidate(row))).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{JingleUnit, PlaylistTrack};
    use crate::testing::station;
    use fadrcast_engine::Kind;
    use fadrcast_library::Points;
    use fadrcast_schedule::Hours;
    use laravel::model::create;
    use laravel::testing::prelude::*;

    struct Music(PathBuf);

    impl Music {
        fn new(name: &str) -> Self {
            let folder = std::env::temp_dir().join(format!("fadrcast-autodj-{name}-{}", std::process::id()));
            std::fs::create_dir_all(&folder).unwrap();
            Self(folder)
        }

        /// Tracks of one minute.
        async fn tracks(&self, names: &[&str]) -> laravel::Result<Vec<i64>> {
            let mut ids = Vec::new();
            for name in names {
                std::fs::write(self.0.join(name), "")?;
                let track = create!(Track {
                    station_id: station().await?.id,
                    path: *name,
                    title: *name,
                    duration_ms: 60_000,
                    loudness: Some(-20.),
                    peak: Some(-10.),
                    size: 0,
                    modified_at: 0,
                    fingerprint: *name,
                    added_at: 0,
                });
                ids.push(track.await?.id);
            }
            Ok(ids)
        }
    }

    impl Drop for Music {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    async fn playlist(name: &str, mode: PlaylistMode, tracks: &[i64]) -> laravel::Result<i64> {
        let station_id = station().await?.id;
        let id = create!(Playlist { station_id, name, mode }).await?.id;
        for (position, track_id) in tracks.iter().enumerate() {
            create!(PlaylistTrack { playlist_id: id, track_id: *track_id, position: position as i64 }).await?;
        }
        Ok(id)
    }

    async fn titles(planner: &mut Planner, count: usize) -> laravel::Result<Vec<String>> {
        let mut titles = Vec::new();
        for _ in 0..count {
            titles.push(planner.next().await?.map_or_else(|| "nothing".into(), |item| item.title));
        }
        Ok(titles)
    }

    #[laravel::test(app = crate::testing::create)]
    async fn a_playlist_plays_in_order_and_skips_what_is_gone(_app: Application) -> laravel::Result<()> {
        let music = Music::new("order");
        let tracks = music.tracks(&["a", "b", "c"]).await?;
        let id = playlist("In order", PlaylistMode::Sequential, &tracks).await?;
        let mut station = station().await?;
        update!(station { playlist_id: id }).await?;
        let mut planner = Planner::new(station.id, music.0.clone());
        assert_eq!(titles(&mut planner, 4).await?, ["a", "b", "c", "a"]);
        std::fs::remove_file(music.0.join("b"))?;
        assert_eq!(titles(&mut planner, 2).await?, ["c", "a"]);
        assert!(Track::find_or_fail(tracks[1]).await?.missing);
        Ok(())
    }

    #[laravel::test(app = crate::testing::create)]
    async fn a_change_of_mind_leaves_no_trace(_app: Application) -> laravel::Result<()> {
        let music = Music::new("undo");
        let tracks = music.tracks(&["a", "b", "c"]).await?;
        let id = playlist("In order", PlaylistMode::Sequential, &tracks).await?;
        let mut station = station().await?;
        update!(station { playlist_id: id }).await?;
        let mut planner = Planner::new(station.id, music.0.clone());
        assert_eq!(titles(&mut planner, 2).await?, ["a", "b"]);
        planner.forget_planned().await?;
        assert_eq!(Track::find_or_fail(tracks[1]).await?.chosen_at, None);
        assert_eq!(titles(&mut planner, 1).await?, ["b"], "b was never on air: it is still its turn");
        Ok(())
    }

    #[laravel::test(app = crate::testing::create)]
    async fn the_schedule_applies_when_the_track_will_start(_app: Application) -> laravel::Result<()> {
        let music = Music::new("schedule");
        let tracks = music.tracks(&["usual", "morning"]).await?;
        let usual = playlist("Usual", PlaylistMode::Shuffle, &tracks[..1]).await?;
        let morning = playlist("Morning", PlaylistMode::Shuffle, &tracks[1..]).await?;
        let mut station = station().await?;
        update!(station { playlist_id: usual, crossfade: 0. }).await?;
        // The slot starts a minute from now: during the first track, which lasts a minute.
        let minute = i64::from(station.local_minute(now() + 60));
        create!(Slot {
            station_id: station.id,
            playlist_id: morning,
            days: vec![(minute / 1440) as u8],
            starts_at: minute % 1440,
            ends_at: (minute + 60) % 1440,
        })
        .await?;
        let mut planner = Planner::new(station.id, music.0.clone());
        assert_eq!(titles(&mut planner, 2).await?, ["usual", "morning"]);
        Ok(())
    }

    #[laravel::test(app = crate::testing::create)]
    async fn jingles_come_between_tracks(_app: Application) -> laravel::Result<()> {
        let music = Music::new("jingles");
        let tracks = music.tracks(&["song", "other song", "jingle"]).await?;
        crate::library::sort(vec![tracks[2]], Category::Jingle).await?;
        let jingles = playlist("Jingles", PlaylistMode::Shuffle, &tracks[2..]).await?;
        let mut station = station().await?;
        update!(station { jingle_playlist_id: jingles, jingle_every: 2, jingle_unit: JingleUnit::Tracks }).await?;
        let mut planner = Planner::new(station.id, music.0.clone());
        let mut played = Vec::new();
        for _ in 0..6 {
            let item = planner.next().await?.expect("something to play");
            assert_eq!(item.gain, 4., "from -20 to -16 LUFS");
            played.push(item.kind);
        }
        use Kind::{Jingle, Music as Song};
        assert_eq!(played, [Song, Song, Jingle, Song, Song, Jingle]);
        Ok(())
    }

    #[laravel::test(app = crate::testing::create)]
    async fn tracks_start_where_the_previous_one_lets_them(_app: Application) -> laravel::Result<()> {
        let music = Music::new("points");
        let tracks = music.tracks(&["plain", "suggested", "chosen", "jingle", "last"]).await?;
        let set = async |index: usize, points: Points, by_hand: Vec<Point>| -> laravel::Result<()> {
            let mut track = Track::find_or_fail(tracks[index]).await?;
            update!(track { points, points_by_hand: by_hand }).await?;
            Ok(())
        };
        let points = |start, next, end| Points { start, intro: None, next, end };
        set(1, points(Some(1000), Some(50_000), Some(58_000)), vec![]).await?;
        set(2, points(None, Some(57_500), None), vec![Point::Next]).await?;
        crate::library::sort(vec![tracks[3]], Category::Jingle).await?;
        let mut jingle = Track::find_or_fail(tracks[3]).await?;
        update!(jingle { duration_ms: 2000 }).await?;
        let id = playlist("In order", PlaylistMode::Sequential, &tracks[..3]).await?;
        create!(PlaylistTrack { playlist_id: id, track_id: tracks[3], position: 3 }).await?;
        create!(PlaylistTrack { playlist_id: id, track_id: tracks[4], position: 4 }).await?;
        let mut station = station().await?;
        update!(station { playlist_id: id, crossfade: 4. }).await?;
        let mut planner = Planner::new(station.id, music.0.clone());
        let mut played = Vec::new();
        for _ in 0..6 {
            let item = planner.next().await?.expect("something to play");
            played.push((item.starts_at, item.ends_at, item.tail, item.mix.seconds, item.mix.fade_in));
        }
        assert_eq!(
            played,
            [
                (0., None, 4., 0., false),
                (1., Some(58.), 8., 4., true),
                (0., None, 2.5, 8., false),
                (0., None, 0., 2., false),
                (0., None, 4., 0., false),
                (0., None, 4., 4., true),
            ],
            "the point chosen by hand holds for a jingle too, but not longer than it"
        );
        Ok(())
    }

    #[laravel::test(app = crate::testing::create)]
    async fn an_ad_never_passes_for_music(_app: Application) -> laravel::Result<()> {
        let music = Music::new("ads");
        let tracks = music.tracks(&["ad", "podcast", "jingle", "song"]).await?;
        for (id, category) in tracks.iter().zip([Category::Ad, Category::Podcast, Category::Jingle]) {
            crate::library::sort(vec![*id], category).await?;
        }
        let mut station = station().await?;
        let mut planner = Planner::new(station.id, music.0.clone());
        assert_eq!(titles(&mut planner, 3).await?, ["song"; 3], "nothing is scheduled: only music");
        let ads = playlist("Ads", PlaylistMode::Shuffle, &tracks[..1]).await?;
        update!(station { playlist_id: ads }).await?;
        planner.forget_planned().await?;
        assert_eq!(planner.next().await?.expect("the ad").kind, Kind::Ad);
        Ok(())
    }

    #[laravel::test(app = crate::testing::create)]
    async fn an_ad_waits_for_its_period(_app: Application) -> laravel::Result<()> {
        let music = Music::new("periods");
        let tracks = music.tracks(&["over", "morning", "always", "song"]).await?;
        let mut station = station().await?;
        update!(station { timezone: "Europe/Paris" }).await?;
        let over = Period { ends_on: Some("2026-03-28".parse().unwrap()), ..Period::default() };
        let hours = vec![Hours { starts_at: 7 * 60, ends_at: 9 * 60 }];
        let morning = Period { days: vec![0, 1, 2, 3, 4], hours, ..Period::default() };
        for (id, periods) in [(tracks[0], vec![over]), (tracks[1], vec![morning]), (tracks[2], vec![])] {
            let mut track = Track::find_or_fail(id).await?;
            update!(track { category: Category::Ad, periods }).await?;
        }
        let id = playlist("Ads", PlaylistMode::Sequential, &tracks[..3]).await?;
        let ads = Playlist::find_or_fail(id).await?;
        let allowed = async |at| -> laravel::Result<Vec<i64>> {
            let candidates = candidates(&station, Some(&ads), at).await?;
            Ok(candidates.into_iter().map(|(_, track)| track.track_id).collect())
        };
        // In Paris, clocks go from 2:00 to 3:00 on Sunday 29 March 2026: 8:30 is one hour earlier in UTC on Monday.
        const FRIDAY: i64 = 1_774_596_600;
        assert_eq!(allowed(FRIDAY).await?, tracks[..3], "Friday 27 at 8:30");
        assert_eq!(allowed(FRIDAY + 86_400).await?, [tracks[0], tracks[2]], "Saturday 28");
        assert_eq!(allowed(FRIDAY + 3 * 86_400 - 3600).await?, [tracks[1], tracks[2]], "Monday 30 at 8:30");
        assert_eq!(allowed(FRIDAY + 3 * 86_400).await?, [tracks[2]], "Monday 30 at 9:30");
        Ok(())
    }

    #[laravel::test(app = crate::testing::create)]
    async fn an_empty_library_has_nothing_to_play(_app: Application) -> laravel::Result<()> {
        assert_eq!(Planner::new(station().await?.id, "/nowhere".into()).next().await?, None);
        Ok(())
    }
}
