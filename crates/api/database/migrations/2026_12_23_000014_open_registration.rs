// SPDX-License-Identifier: AGPL-3.0-only
use laravel::db::Transaction;

/// Who may create an account, and the links sent by e-mail to do it.
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    // One row at most: what the administrator decided for the whole server.
    tx.schema()
        .create("installations", |table| {
            table.id();
            // `closed`, `invitation` or `open`.
            table.string("registration").default("closed");
            table.timestamps();
        })
        .await?;
    tx.schema()
        .create("email_links", |table| {
            table.id();
            // `account` or `password`.
            table.string("purpose");
            table.string("email").index();
            // Only the hash of the secret part of the link.
            table.string("token").unique();
            table.big_integer("expires_at");
            table.timestamps();
        })
        .await
}
