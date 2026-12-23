// SPDX-License-Identifier: AGPL-3.0-only
use laravel::db::Transaction;

/// What plays at a given time, over the clocks: ads, news, time signals.
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("interruptions", |table| {
            table.id();
            table.foreign_id("station_id").constrained().cascade_on_delete();
            table.string("name");
            table.boolean("active").default(true);
            table.json("days");
            // Minutes since midnight. `every` and `until` go together.
            table.integer("starts_at");
            table.integer("every").nullable();
            table.integer("until").nullable();
            // Cut the track on air, or wait for its end.
            table.boolean("on_time").default(true);
            // One of the two. Without any, it was deleted: nothing plays.
            table.foreign_id("track_id").nullable().constrained().null_on_delete();
            table.foreign_id("playlist_id").nullable().constrained().null_on_delete();
            table.integer("count").default(1);
            // `shuffle` or `sequential`.
            table.string("mode").default("shuffle");
            // Of the last track played in order.
            table.big_integer("cursor").nullable();
            table.foreign_id("intro_id").nullable().references("tracks").null_on_delete();
            table.foreign_id("outro_id").nullable().references("tracks").null_on_delete();
            // Which one goes first at the same time.
            table.integer("position").default(0);
            // Unix time of the last one that played or was given up: they never happen twice.
            table.big_integer("done_at").default(0);
            table.timestamps();
            table.unique(["station_id", "name"]);
        })
        .await?;
    tx.schema()
        .create("missed_interruptions", |table| {
            table.id();
            table.foreign_id("station_id").constrained().cascade_on_delete();
            // Its name at that time.
            table.string("name");
            // `live` or `empty`.
            table.string("reason");
            table.big_integer("due_at");
            table.index(["station_id", "due_at"]);
        })
        .await?;
    tx.schema()
        .alter("plays", |table| {
            // Name of the one that asked for it, at that time: an advertiser may want to know years later.
            table.string("interruption").nullable();
        })
        .await
}
