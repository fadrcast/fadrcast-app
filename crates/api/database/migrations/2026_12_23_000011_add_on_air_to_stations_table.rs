// SPDX-License-Identifier: AGPL-3.0-only
use laravel::db::Transaction;

/// Whether the station is meant to be on air: it goes back there when the server restarts.
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("stations", |table| {
            table.boolean("on_air").default(false);
        })
        .await
}
