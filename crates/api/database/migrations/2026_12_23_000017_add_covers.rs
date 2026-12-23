// SPDX-License-Identifier: AGPL-3.0-only
use laravel::db::Transaction;

/// Images are files: these are their names.
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("tracks", |table| {
            table.string("cover").nullable();
            // Where it was looked for: `file`, or `hand` when someone chose it. Null: not yet.
            table.string("cover_source").nullable();
        })
        .await?;
    tx.schema()
        .alter("stations", |table| {
            table.string("cover").nullable();
        })
        .await
}
