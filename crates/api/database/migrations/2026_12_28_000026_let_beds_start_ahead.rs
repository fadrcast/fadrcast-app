// SPDX-License-Identifier: AGPL-3.0-only
use laravel::db::Transaction;

/// A bed may be heard alone before the voices, and its usual volume is a setting of the station.
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("interruptions", |table| {
            // Seconds.
            table.double("bed_ahead").default(0.0);
        })
        .await?;
    tx.schema()
        .alter("stations", |table| {
            // Decibels under what plays over it.
            table.integer("bed_below").default(18);
        })
        .await
}
