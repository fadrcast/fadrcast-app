// SPDX-License-Identifier: AGPL-3.0-only
use laravel::db::Transaction;

/// The versions of Fadrcast this server went through, and whether it changes by itself.
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("app_updates", |table| {
            table.id();
            table.string("from_version");
            table.string("to_version");
            // Nobody pressed the button.
            table.boolean("automatic");
            table.big_integer("requested_at");
            table.big_integer("finished_at").nullable();
            // `done`, `failed`, `rolled_back` or `broken`.
            table.string("outcome").nullable();
            table.string("reason").nullable();
            table.text("detail").nullable();
            table.timestamps();
        })
        .await?;
    tx.schema()
        .alter("installations", |table| {
            table.boolean("auto_update").default(false);
            // What the administrators were told: nothing else is installed by itself.
            table.string("planned_version").nullable();
            table.big_integer("planned_at").nullable();
            // The last version they were told to install themselves.
            table.string("told_version").nullable();
        })
        .await
}
