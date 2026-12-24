// SPDX-License-Identifier: AGPL-3.0-only
use laravel::db::Transaction;

/// A break can play the ads of the moment, without a playlist.
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("interruptions", |table| {
            // Instead of a file or a playlist.
            table.boolean("ads").default(false);
            // How long it may last with them, intro and outro included.
            table.integer("max_seconds").nullable();
        })
        .await
}
