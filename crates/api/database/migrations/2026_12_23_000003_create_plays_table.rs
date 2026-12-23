// SPDX-License-Identifier: AGPL-3.0-only
use laravel::db::Transaction;

/// What went on air, and when. Moments are Unix timestamps in seconds: statistics compute on them.
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("plays", |table| {
            table.id();
            table.foreign_id("station_id").constrained().cascade_on_delete();
            // The history outlives what it refers to: title and artist are copied.
            table.foreign_id("track_id").nullable().references("tracks").null_on_delete();
            table.foreign_id("playlist_id").nullable().references("playlists").null_on_delete();
            table.string("kind").default("music");
            table.string("title");
            table.string("artist").nullable();
            table.text("path");
            table.big_integer("started_at");
            table.big_integer("ended_at").nullable();
            table.index(["station_id", "started_at"]);
            table.index(["track_id"]);
        })
        .await
}
