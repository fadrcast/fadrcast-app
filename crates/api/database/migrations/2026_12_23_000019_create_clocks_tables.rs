// SPDX-License-Identifier: AGPL-3.0-only
use laravel::db::{self, Transaction};
use std::collections::HashMap;

/// What schedules play: rounds of playlists. Each playlist in use so far becomes a clock of its own.
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("clocks", |table| {
            table.id();
            table.foreign_id("station_id").constrained().cascade_on_delete();
            table.string("name");
            // One of the eight of the interface, from 1.
            table.integer("color").default(1);
            table.timestamps();
            table.unique(["station_id", "name"]);
        })
        .await?;
    tx.schema()
        .create("clock_steps", |table| {
            table.id();
            table.foreign_id("clock_id").constrained().cascade_on_delete();
            table.foreign_id("playlist_id").constrained().cascade_on_delete();
            table.integer("position");
            // How many tracks to play before the next step.
            table.integer("count").default(1);
            // `shuffle` or `sequential`.
            table.string("mode").default("shuffle");
            table.index(["clock_id", "position"]);
        })
        .await?;
    tx.schema()
        .create("clock_cursors", |table| {
            table.id();
            table.foreign_id("clock_id").constrained().cascade_on_delete();
            table.foreign_id("playlist_id").constrained().cascade_on_delete();
            // Of the last track played in order: each clock goes through the playlist at its own pace.
            table.big_integer("position");
            table.unique(["clock_id", "playlist_id"]);
        })
        .await?;
    tx.schema()
        .alter("stations", |table| {
            // What plays outside of the schedule. Without it, all the music of the library.
            table.foreign_id("clock_id").nullable().references("clocks").null_on_delete();
            // Where its clock is, to go on from there after a restart.
            table.json("round").nullable();
        })
        .await?;
    tx.schema()
        .alter("slots", |table| {
            table.foreign_id("clock_id").nullable().constrained().cascade_on_delete();
        })
        .await?;
    make_clocks(tx).await?;
    tx.schema()
        .alter("slots", |table| {
            table.drop_constrained_foreign_id("playlist_id");
            table.big_integer("clock_id").change();
        })
        .await?;
    tx.schema()
        .alter("stations", |table| {
            table.drop_constrained_foreign_id("playlist_id");
            table.drop_constrained_foreign_id("jingle_playlist_id");
            table.drop_column(["jingle_every", "jingle_unit"]);
        })
        .await?;
    tx.schema()
        .alter("playlists", |table| {
            table.drop_column(["mode", "cursor"]);
        })
        .await
}

#[derive(Clone, db::FromRow)]
struct Playlist {
    id: i64,
    station_id: i64,
    name: String,
    mode: String,
    cursor: i64,
}

#[derive(db::FromRow)]
struct Station {
    id: i64,
    name: String,
    playlist_id: Option<i64>,
    jingle_playlist_id: Option<i64>,
    jingle_every: i64,
    jingle_unit: String,
}

async fn make_clocks(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    let all = db::query!(tx, "SELECT id, station_id, name, mode, cursor FROM playlists").select_as::<Playlist>().await?;
    let playlists: HashMap<_, _> = all.into_iter().map(|playlist| (playlist.id, playlist)).collect();
    let stations =
        db::query!(tx, "SELECT id, name, playlist_id, jingle_playlist_id, jingle_every, jingle_unit FROM stations")
            .select_as::<Station>()
            .await?;
    for station in stations {
        let jingles = station.jingle_playlist_id.and_then(|id| playlists.get(&id));
        // A clock counts tracks, and only plays playlists.
        let kept = jingles.filter(|_| station.jingle_unit == "tracks");
        if jingles.is_some() && (kept.is_none() || station.playlist_id.is_none()) {
            tracing::warn!(
                station = station.name,
                "jingles every few minutes, or among the whole library, no longer exist: add them to the clocks"
            );
        }
        let id = station.id;
        let used = db::query!(
            tx,
            "SELECT DISTINCT playlist_id FROM slots WHERE station_id = {id}
             UNION SELECT playlist_id FROM stations WHERE id = {id} AND playlist_id IS NOT NULL"
        )
        .select_as::<Used>()
        .await?;
        for playlist in used.iter().filter_map(|used| playlists.get(&used.playlist_id)) {
            // The colour it had in the schedule.
            let (id, station_id, name) = (playlist.id, playlist.station_id, &playlist.name);
            let color = (id - 1) % 8 + 1;
            let clock_id = db::query!(
                tx,
                "INSERT INTO clocks (station_id, name, color, created_at, updated_at)
                 VALUES ({station_id}, {name}, {color}, CURRENT_TIMESTAMP, CURRENT_TIMESTAMP) RETURNING id"
            )
            .insert_returning_id()
            .await?
            .ok_or_else(|| laravel::Error::msg("a clock was not created"))?;
            let count = if kept.is_some() { station.jingle_every.max(1) } else { 1 };
            add_step(tx, clock_id, 0, playlist, count).await?;
            if let Some(jingles) = kept {
                add_step(tx, clock_id, 1, jingles, 1).await?;
            }
            db::query!(tx, "UPDATE slots SET clock_id = {clock_id} WHERE playlist_id = {id}").update().await?;
            db::query!(tx, "UPDATE stations SET clock_id = {clock_id} WHERE playlist_id = {id}").update().await?;
        }
    }
    Ok(())
}

#[derive(db::FromRow)]
struct Used {
    playlist_id: i64,
}

async fn add_step(
    tx: &mut Transaction<'_>,
    clock_id: i64,
    position: i64,
    playlist: &Playlist,
    count: i64,
) -> laravel::Result<()> {
    let Playlist { id, mode, cursor, .. } = playlist;
    db::query!(
        tx,
        "INSERT INTO clock_steps (clock_id, playlist_id, position, count, mode)
         VALUES ({clock_id}, {id}, {position}, {count}, {mode})"
    )
    .insert()
    .await?;
    if mode == "sequential" && *cursor >= 0 {
        db::query!(
            tx,
            "INSERT INTO clock_cursors (clock_id, playlist_id, position) VALUES ({clock_id}, {id}, {cursor})
             ON CONFLICT DO NOTHING"
        )
        .insert()
        .await?;
    }
    Ok(())
}
