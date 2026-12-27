// SPDX-License-Identifier: AGPL-3.0-only
use laravel::db::Transaction;

/// A voice may speak over music, which goes on from one file of the interruption to the next.
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("interruptions", |table| {
            table.foreign_id("bed_id").nullable().references("tracks").null_on_delete();
            // Decibels under what plays over it.
            table.integer("bed_below").default(18);
            // Under the intro and the outro too.
            table.boolean("bed_around").default(false);
        })
        .await
}
