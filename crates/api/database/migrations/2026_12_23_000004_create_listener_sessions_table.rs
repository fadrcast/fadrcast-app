// SPDX-License-Identifier: AGPL-3.0-only
use laravel::db::Transaction;

/// One row per listening, from connection to disconnection. Never holds an address.
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("listener_sessions", |table| {
            table.id();
            table.foreign_id("station_id").constrained().cascade_on_delete();
            // Identifier given by Icecast, reused after it restarts.
            table.big_integer("client_id");
            table.big_integer("connected_at");
            table.big_integer("disconnected_at").nullable();
            // Last time Icecast reported this listener.
            table.big_integer("last_seen_at");
            // The disconnection happened while nobody was watching: its time is the last sighting.
            table.boolean("end_estimated").default(false);
            table.string("ip_hash").length(32).nullable();
            table.string("country").length(2).nullable();
            table.string("user_agent").nullable();
            table.boolean("is_bot").default(false);
            table.index(["station_id", "connected_at"]);
            table.index(["station_id", "disconnected_at"]);
        })
        .await
}
