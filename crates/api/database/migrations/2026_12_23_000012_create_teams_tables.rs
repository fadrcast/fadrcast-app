// SPDX-License-Identifier: AGPL-3.0-only
use laravel::db::{self, Transaction};

/// People work in teams, and stations belong to teams. What existed before goes to a first team.
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("teams", |table| {
            table.id();
            table.string("name");
            table.timestamps();
        })
        .await?;
    tx.schema()
        .create("members", |table| {
            table.id();
            table.foreign_id("team_id").constrained().cascade_on_delete();
            table.foreign_id("user_id").constrained().cascade_on_delete();
            // `owner`, `admin` or `editor`.
            table.string("role");
            table.timestamps();
            table.unique(["team_id", "user_id"]);
            table.index(["user_id"]);
        })
        .await?;
    tx.schema()
        .create("invitations", |table| {
            table.id();
            table.foreign_id("team_id").constrained().cascade_on_delete();
            table.string("role");
            // Only the hash of the secret part of the link.
            table.string("token").unique();
            table.string("email").nullable();
            table.big_integer("expires_at");
            table.timestamps();
        })
        .await?;
    tx.schema()
        .alter("users", |table| {
            // Manages the accounts of the server, and nothing in the teams of the others.
            table.boolean("is_admin").default(false);
        })
        .await?;
    tx.schema()
        .alter("stations", |table| {
            table.foreign_id("team_id").nullable().constrained().cascade_on_delete();
            // Its music, relative to the music folder of the server. Empty: that folder itself.
            table.string("folder").default("");
        })
        .await?;

    let people = db::query!(tx, "SELECT COUNT(*) FROM users").scalar::<i64>().await?.unwrap_or(0);
    let station = db::query!(tx, "SELECT name FROM stations ORDER BY id LIMIT 1").scalar::<String>().await?;
    if people > 0 || station.is_some() {
        let name = station.unwrap_or_else(|| "Fadrcast".into());
        db::query!(
            tx,
            "INSERT INTO teams (name, created_at, updated_at) VALUES ({name}, CURRENT_TIMESTAMP, CURRENT_TIMESTAMP)"
        )
        .insert()
        .await?;
        // The oldest administrator owns the team; the others keep what they could do.
        db::query!(
            tx,
            "INSERT INTO members (team_id, user_id, role, created_at, updated_at)
             SELECT (SELECT MIN(id) FROM teams), id,
             CASE WHEN id = (SELECT MIN(id) FROM users WHERE role = 'admin') THEN 'owner' ELSE role END,
             CURRENT_TIMESTAMP, CURRENT_TIMESTAMP FROM users"
        )
        .insert()
        .await?;
        db::query!(tx, "UPDATE users SET is_admin = (role = 'admin')").update().await?;
        db::query!(tx, "UPDATE stations SET team_id = (SELECT MIN(id) FROM teams)").update().await?;
    }
    tx.schema()
        .alter("users", |table| {
            table.drop_column("role");
        })
        .await?;
    tx.schema()
        .alter("stations", |table| {
            table.big_integer("team_id").change();
        })
        .await
}
