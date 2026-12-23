// SPDX-License-Identifier: AGPL-3.0-only
use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("stations", |table| {
            table.id();
            table.string("name");
            table.string("mount").unique();
            table.string("timezone").default("UTC");
            // What plays outside of the schedule. SQLite accepts a table that is created later.
            table.foreign_id("playlist_id").nullable().references("playlists").null_on_delete();
            // Seconds of mix between two tracks.
            table.double("crossfade").default(3.0);
            table.boolean("normalize").default(true);
            table.foreign_id("jingle_playlist_id").nullable().references("playlists").null_on_delete();
            table.integer("jingle_every").default(4);
            table.string("jingle_unit").default("tracks");
            table.timestamps();
        })
        .await
}
