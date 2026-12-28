// SPDX-License-Identifier: AGPL-3.0-only
use laravel::db::Transaction;

/// Access keys for AI assistants: one station each, and what they may do there.
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("api_keys", |table| {
            table.id();
            table.foreign_id("station_id").constrained().cascade_on_delete();
            // It acts as this person, for as long as they are in the team of the station.
            table.foreign_id("user_id").constrained().cascade_on_delete();
            table.string("name");
            // Hash of the key.
            table.string("token").unique();
            // `read` or `edit`.
            table.string("access");
            table.big_integer("last_used_at").nullable();
            table.timestamps();
        })
        .await
}
