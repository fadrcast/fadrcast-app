// SPDX-License-Identifier: AGPL-3.0-only
use laravel::db::Transaction;

/// A station may refuse some countries, or keep to some.
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("stations", |table| {
            table.string("geo_mode").default("off");
            table.text("geo_countries").nullable();
        })
        .await
}
