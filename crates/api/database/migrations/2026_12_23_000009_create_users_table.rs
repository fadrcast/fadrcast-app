// SPDX-License-Identifier: AGPL-3.0-only
use laravel::db::Transaction;

/// People who sign in to the interface. DJs have their own accounts: see `djs`.
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("users", |table| {
            table.id();
            table.string("name");
            table.string("email").unique();
            table.string("password");
            table.string("role").default("editor");
            table.remember_token();
            table.timestamps();
        })
        .await
}
