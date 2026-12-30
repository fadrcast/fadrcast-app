// SPDX-License-Identifier: AGPL-3.0-only
use laravel::db::Transaction;

/// How long an artist and a title stay away, in minutes. 0 changes nothing to the stations already there.
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("stations", |table| {
            table.integer("artist_gap").default(0);
            table.integer("title_gap").default(0);
        })
        .await
}
