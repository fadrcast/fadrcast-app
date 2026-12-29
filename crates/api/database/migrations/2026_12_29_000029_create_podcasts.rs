// SPDX-License-Identifier: AGPL-3.0-only
use laravel::db::{self, Transaction};

/// Episodes that come by themselves from the feeds of podcasts, and files that follow an address.
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("podcasts", |table| {
            table.id();
            table.foreign_id("station_id").constrained().cascade_on_delete();
            // Nothing once someone deleted it.
            table.foreign_id("playlist_id").nullable().constrained().null_on_delete();
            table.text("url");
            table.string("title");
            // Address of its image, and the image itself.
            table.text("image").nullable();
            table.string("cover").nullable();
            // How many episodes stay. Nothing: all of them.
            table.big_integer("keep").nullable();
            // Days an episode may go on air once it is out. Nothing: always.
            table.big_integer("days").nullable();
            table.text("etag").nullable();
            table.text("last_modified").nullable();
            // Nothing: to be read as soon as possible.
            table.big_integer("checked_at").nullable();
            table.text("error").nullable();
            table.timestamps();
            table.unique(["station_id", "url"]);
        })
        .await?;
    tx.schema()
        .create("podcast_episodes", |table| {
            table.id();
            table.foreign_id("podcast_id").constrained().cascade_on_delete();
            // Nothing before it arrives, and once someone deleted it.
            table.foreign_id("track_id").nullable().unique().constrained().null_on_delete();
            table.text("guid");
            table.text("url");
            table.text("title");
            table.big_integer("published_at");
            // Where the file was put. It stays when the file is deleted: it does not come back.
            table.text("path").nullable();
            table.text("error").nullable();
            table.unique(["podcast_id", "guid"]);
        })
        .await?;
    tx.schema()
        .create("remote_files", |table| {
            table.id();
            table.foreign_id("station_id").constrained().cascade_on_delete();
            // Nothing before it arrives.
            table.foreign_id("track_id").nullable().unique().constrained().cascade_on_delete();
            table.text("url");
            // What to call it once it is there, and when it may go on air.
            table.string("title").nullable();
            table.json("periods").default("[]");
            // Minutes between two looks at the address. Nothing: it is read once.
            table.big_integer("every").nullable();
            table.text("path").nullable();
            table.text("etag").nullable();
            table.text("last_modified").nullable();
            table.big_integer("checked_at").nullable();
            table.big_integer("changed_at").nullable();
            table.text("error").nullable();
            table.timestamps();
        })
        .await?;
    // Until now, only ads had periods: those of a file that is no longer one meant nothing.
    db::query!(tx, "UPDATE tracks SET periods = '[]' WHERE category <> 'ad'").update().await?;
    Ok(())
}
