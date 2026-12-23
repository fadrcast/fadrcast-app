// SPDX-License-Identifier: AGPL-3.0-only
use laravel::db::{self, Transaction};

/// Every station has its own tracks, and its own DJs whatever the names used elsewhere.
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("tracks", |table| {
            table.foreign_id("station_id").nullable().constrained().cascade_on_delete();
        })
        .await?;
    db::query!(tx, "UPDATE tracks SET station_id = (SELECT MIN(id) FROM stations)").update().await?;
    // Without a station, nobody chose them: they will be found again.
    db::query!(tx, "DELETE FROM tracks WHERE station_id IS NULL").delete().await?;
    tx.schema()
        .alter("tracks", |table| {
            table.big_integer("station_id").change();
            table.drop_unique(["path"]);
            table.unique(["station_id", "path"]);
        })
        .await?;
    tx.schema()
        .alter("djs", |table| {
            table.drop_unique(["username"]);
            table.unique(["station_id", "username"]);
        })
        .await
}
