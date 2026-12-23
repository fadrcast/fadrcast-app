// SPDX-License-Identifier: AGPL-3.0-only
use laravel::db::Transaction;

/// The files of the music folder.
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("tracks", |table| {
            table.id();
            // Relative to the music folder, which may move.
            table.text("path").unique();
            table.string("title");
            table.string("artist").nullable();
            table.string("album").nullable();
            table.string("genre").nullable();
            table.big_integer("duration_ms").default(0);
            // Loudness in LUFS and highest peak in dBTP. Empty when the format cannot be measured.
            table.double("loudness").nullable();
            table.double("peak").nullable();
            // Tell whether the file changed without reading it.
            table.big_integer("size");
            table.big_integer("modified_at");
            // SHA-256 of the content: recognises a file that moved.
            table.string("fingerprint");
            // Why the file cannot be played.
            table.text("error").nullable();
            table.boolean("missing").default(false);
            // Corrected by hand: a scan leaves title, artist, album and genre alone.
            table.boolean("edited").default(false);
            // Last time it was chosen to go on air.
            table.big_integer("chosen_at").nullable();
            table.big_integer("added_at");
            table.index(["fingerprint"]);
        })
        .await
}
