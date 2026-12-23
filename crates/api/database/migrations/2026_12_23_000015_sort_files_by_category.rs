// SPDX-License-Identifier: AGPL-3.0-only
use laravel::db::{self, Transaction};

/// Files and playlists are music, jingles, podcasts or ads. So far, only the playlist of jingles told.
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    for table in ["tracks", "playlists"] {
        // `music`, `jingle`, `podcast` or `ad`.
        tx.schema().alter(table, |table| {
            table.string("category").default("music");
        }).await?;
    }
    tx.schema().alter("tracks", |table| {
            table.index(["station_id", "category"]);
        }).await?;
    db::query!(
        tx,
        "UPDATE playlists SET category = 'jingle'
         WHERE id IN (SELECT jingle_playlist_id FROM stations WHERE jingle_playlist_id IS NOT NULL)"
    )
    .update()
    .await?;
    db::query!(
        tx,
        "UPDATE tracks SET category = 'jingle' WHERE id IN
         (SELECT track_id FROM playlist_tracks JOIN playlists ON playlists.id = playlist_id WHERE category = 'jingle')"
    )
    .update()
    .await?;
    // A playlist only holds files of its category.
    db::query!(
        tx,
        "DELETE FROM playlist_tracks WHERE (SELECT category FROM tracks WHERE id = track_id)
         <> (SELECT category FROM playlists WHERE id = playlist_id)"
    )
    .delete()
    .await?;
    Ok(())
}
