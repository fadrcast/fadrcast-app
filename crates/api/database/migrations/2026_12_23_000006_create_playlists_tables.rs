// SPDX-License-Identifier: AGPL-3.0-only
use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("playlists", |table| {
            table.id();
            table.foreign_id("station_id").constrained().cascade_on_delete();
            table.string("name");
            table.string("mode").default("shuffle");
            // Position of the last track chosen, when tracks play in order.
            table.big_integer("cursor").default(-1);
            table.timestamps();
            table.unique(["station_id", "name"]);
        })
        .await?;
    tx.schema()
        .create("playlist_tracks", |table| {
            table.id();
            table.foreign_id("playlist_id").constrained().cascade_on_delete();
            table.foreign_id("track_id").constrained().cascade_on_delete();
            table.big_integer("position");
            table.unique(["playlist_id", "track_id"]);
            table.index(["playlist_id", "position"]);
        })
        .await
}
