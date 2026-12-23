// SPDX-License-Identifier: AGPL-3.0-only
use laravel::db::Transaction;

/// The weekly schedule, in the time zone of the station.
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("slots", |table| {
            table.id();
            table.foreign_id("station_id").constrained().cascade_on_delete();
            table.foreign_id("playlist_id").constrained().cascade_on_delete();
            // Days it starts on, from 0 (Monday) to 6 (Sunday).
            table.json("days");
            // Minutes since midnight. An end at or before the start is on the next day.
            table.integer("starts_at");
            table.integer("ends_at");
            // Cut the track on air when the slot starts, instead of waiting for its end.
            table.boolean("on_time").default(false);
            table.timestamps();
        })
        .await
}
