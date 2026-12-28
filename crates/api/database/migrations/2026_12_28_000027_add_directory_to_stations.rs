// SPDX-License-Identifier: AGPL-3.0-only
use laravel::db::Transaction;

/// What a station tells the directories of webradios.
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("stations", |table| {
            table.text("directory").nullable();
        })
        .await
}
