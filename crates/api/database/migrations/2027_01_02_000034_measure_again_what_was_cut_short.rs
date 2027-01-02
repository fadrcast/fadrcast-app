// SPDX-License-Identifier: AGPL-3.0-only
use laravel::db::Transaction;

/// The tags of some MP3 files were taken for sound, and the files for a few milliseconds of it. The next scan reads them
/// again, as if they had just changed.
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.query("UPDATE tracks SET modified_at = 0 WHERE duration_ms < 1000 AND size > 100000 AND error IS NULL")
        .update()
        .await?;
    Ok(())
}
