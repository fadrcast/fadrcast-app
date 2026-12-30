// SPDX-License-Identifier: AGPL-3.0-only
//! Accounts, their teams and their stations, which come and go together.

use crate::audience::now;
use crate::channels::Channels;
use crate::config::Radio;
use crate::models::{EmailLink, Invitation, Member, Role, Station, Team, User};
use crate::stations;
use laravel::hash::Password;
use laravel::model::create;
use std::path::Path;

pub struct NewAccount {
    pub name: String,
    pub email: String,
    pub password: Password,
    pub is_admin: bool,
}

/// Every account has a team of its own. The first one finds a station ready there.
pub async fn create(account: NewAccount) -> laravel::Result<User> {
    laravel::db::transaction(async |_| {
        let first = User::query().count().await? == 0;
        let NewAccount { name, email, password, is_admin } = account;
        let user = create!(User { name, email, password, is_admin }).await?;
        // The team of a station that was on air before anyone had an account.
        let team = match Team::query().first().await?.filter(|_| first) {
            Some(team) => team,
            None => create!(Team { name: &user.name }).await?,
        };
        create!(Member { team_id: team.id, user_id: user.id, role: Role::Owner }).await?;
        if first && Station::query().count().await? == 0 {
            let config = laravel::config();
            let radio = config.section::<Radio>();
            let media = radio.media(&config.app);
            stations::open(&media, team.id, &radio.station_name, &radio.station_timezone, None).await?;
        }
        Ok(user)
    })
    .await
}

/// Delete an account, and the teams where nobody else is left.
pub async fn delete(user: User, channels: &Channels) -> laravel::Result<()> {
    let mut alone = Vec::new();
    for mine in Member::query().filter(Member::user_id.eq(user.id)).get().await? {
        let others =
            Member::query().filter(Member::team_id.eq(mine.team_id) & Member::user_id.ne(user.id)).get().await?;
        let team = Team::find_or_fail(mine.team_id).await?;
        if others.is_empty() {
            alone.push(team);
        } else if mine.role == Role::Owner && others.iter().all(|other| other.role != Role::Owner) {
            let message = format!("Nobody else owns the team {}: give it another owner first.", team.name);
            return Err(laravel::abort_with(409, message));
        }
    }
    for team in alone {
        delete_team(team, channels).await?;
    }
    user.delete().await?;
    Ok(())
}

/// Links that nobody followed hold an address for nothing.
pub async fn forget_old_links() -> laravel::Result<()> {
    Invitation::query().filter(Invitation::expires_at.lt(now())).delete().await?;
    EmailLink::query().filter(EmailLink::expires_at.lt(now())).delete().await?;
    Ok(())
}

pub async fn delete_team(team: Team, channels: &Channels) -> laravel::Result<()> {
    for station in Station::query().filter(Station::team_id.eq(team.id)).get().await? {
        delete_station(station, channels).await?;
    }
    team.delete().await?;
    Ok(())
}

/// Leave the air, then delete the station with everything it has, its files too.
pub async fn delete_station(station: Station, channels: &Channels) -> laravel::Result<()> {
    channels.close(&station).await?;
    let mut folders = vec![channels.data(station.id)];
    if !station.folder.is_empty() {
        // Before the station itself: the folder must never look like music of another one.
        folders.push(channels.media(&station));
    }
    laravel::task::spawn_blocking(move || folders.iter().try_for_each(|folder| remove(folder))).await??;
    let message = crate::geo::message(station.id);
    let station_id = station.id;
    station.delete().await?;
    // Another station may get its number.
    if let Err(error) = std::fs::remove_file(&message)
        && error.kind() != std::io::ErrorKind::NotFound
    {
        tracing::warn!(%error, "the message of a deleted station stays");
    }
    if let Err(error) = channels.shelter().clear_sound(station_id) {
        tracing::warn!(%error, "the standby sound of a deleted station stays");
    }
    Ok(())
}

fn remove(folder: &Path) -> std::io::Result<()> {
    match std::fs::remove_dir_all(folder) {
        Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}
