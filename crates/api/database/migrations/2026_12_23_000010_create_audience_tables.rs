// SPDX-License-Identifier: AGPL-3.0-only
use laravel::db::Transaction;

/// What remains of the audience once the listenings themselves are deleted. Nothing here is about a person.
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("audience_hours", |table| {
            table.id();
            table.foreign_id("station_id").constrained().cascade_on_delete();
            table.big_integer("starts_at");
            table.big_integer("listens");
            table.big_integer("seconds");
            table.big_integer("peak");
            table.unique(["station_id", "starts_at"]);
        })
        .await?;
    // Listeners of several days do not add up: each day, week and month has its own row.
    tx.schema()
        .create("audience_periods", |table| {
            table.id();
            table.foreign_id("station_id").constrained().cascade_on_delete();
            table.string("unit");
            table.string("starts_on").length(10);
            table.big_integer("listeners");
            table.big_integer("listens");
            table.big_integer("seconds");
            table.big_integer("mean").nullable();
            table.big_integer("median").nullable();
            table.big_integer("peak");
            table.unique(["station_id", "unit", "starts_on"]);
        })
        .await?;
    tx.schema()
        .alter("plays", |table| {
            table.foreign_id("slot_id").nullable().references("slots").null_on_delete();
            table.big_integer("audience_seconds").nullable();
            table.big_integer("audience_departures").nullable();
            table.double("audience_expected").nullable();
        })
        .await?;
    // Listenings before this moment are deleted, or about to be.
    tx.schema()
        .alter("stations", |table| {
            table.big_integer("audience_since").nullable();
        })
        .await
}
