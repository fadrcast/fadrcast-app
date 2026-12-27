// SPDX-License-Identifier: AGPL-3.0-only
use laravel::db::Transaction;

/// The public API may keep quiet about an interruption.
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("interruptions", |table| {
            table.boolean("public").default(true);
        })
        .await
}
