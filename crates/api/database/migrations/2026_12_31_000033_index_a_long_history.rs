// SPDX-License-Identifier: AGPL-3.0-only
use laravel::db::Transaction;

/// The history and the listenings only grow: what is asked of them all day must not read them whole.
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("plays", |table| {
            // Its rows come out in the order of their identifiers, as the history is shown.
            table.index(["station_id"]);
            // Deleting a playlist or a slot looks for what played from it.
            table.index(["playlist_id"]);
            table.index(["slot_id"]);
        })
        .await?;
    // Deleting a track looks for the playlists that hold it.
    tx.schema()
        .alter("playlist_tracks", |table| {
            table.index(["track_id"]);
        })
        .await?;
    // What goes on and who listens now: a handful of rows among all the others.
    tx.query("CREATE INDEX plays_on_air_index ON plays (station_id) WHERE ended_at IS NULL").statement().await?;
    tx.query("CREATE INDEX listener_sessions_open_index ON listener_sessions (station_id) WHERE disconnected_at IS NULL")
        .statement()
        .await?;
    Ok(())
}
