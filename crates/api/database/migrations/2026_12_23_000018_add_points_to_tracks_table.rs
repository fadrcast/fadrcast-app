// SPDX-License-Identifier: AGPL-3.0-only
use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("tracks", |table| {
            // In use, suggested by the last scan, and names of those chosen by hand.
            table.json("points").default("{}");
            table.json("points_found").default("{}");
            table.json("points_by_hand").default("[]");
            // Files imported before are still to be looked at.
            table.boolean("analysed").default(false);
        })
        .await
}
