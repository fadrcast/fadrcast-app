// SPDX-License-Identifier: AGPL-3.0-only
use laravel::db::Transaction;

/// People who may take the air live.
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("djs", |table| {
            table.id();
            table.foreign_id("station_id").constrained().cascade_on_delete();
            table.string("name");
            // What they type in their streaming software.
            table.string("username").unique();
            table.string("password");
            table.boolean("enabled").default(true);
            table.big_integer("last_live_at").nullable();
            table.timestamps();
        })
        .await
}
