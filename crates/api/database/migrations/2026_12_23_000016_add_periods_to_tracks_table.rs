// SPDX-License-Identifier: AGPL-3.0-only
use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("tracks", |table| {
            // When an ad may go on air. Empty: always.
            table.json("periods").default("[]");
        })
        .await
}
