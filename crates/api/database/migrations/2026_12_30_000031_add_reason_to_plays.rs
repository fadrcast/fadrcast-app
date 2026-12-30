// SPDX-License-Identifier: AGPL-3.0-only
use laravel::db::Transaction;

/// Why each thing went on air. Kept as long as the history: it is in the same row.
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("plays", |table| {
            table.json("reason").nullable();
        })
        .await
}
