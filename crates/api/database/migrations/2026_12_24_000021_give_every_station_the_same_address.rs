// SPDX-License-Identifier: AGPL-3.0-only
use crate::stations::slug;
use laravel::db::{self, Transaction};

/// The stream of the first station had an address of its own, `/live`: it gets one like the others. Its music follows
/// when the server starts.
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    let first =
        db::query!(tx, "SELECT id, name FROM stations WHERE folder = ''").select_as::<(i64, String)>().await?;
    for (id, name) in first {
        let slug = slug(&name);
        let mut mount = format!("/stream/{slug}");
        let mut copy = 1;
        while db::query!(tx, "SELECT count(*) FROM stations WHERE mount = {mount} AND id <> {id}")
            .scalar::<i64>()
            .await?
            .unwrap_or(0)
            > 0
        {
            copy += 1;
            mount = format!("/stream/{slug}-{copy}");
        }
        db::query!(tx, "UPDATE stations SET mount = {mount} WHERE id = {id}").update().await?;
    }
    Ok(())
}
