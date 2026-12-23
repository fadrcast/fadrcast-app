// SPDX-License-Identifier: AGPL-3.0-only
//! Teams: who runs which stations, and what each one may do there.

use crate::accounts;
use crate::channels::Channels;
use crate::models::{Invitation, Member, Role, Station, Team, User};
use laravel::auth::Authenticated;
use laravel::http::{Created, Next, NoContent, Request, Response, middleware};
use laravel::model::{create, update};
use laravel::prelude::*;
use serde::Serialize;

/// A team of the person who is signed in.
#[derive(Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "api.ts"))]
pub struct Membership {
    id: i64,
    name: String,
    role: Role,
    stations: Vec<StationName>,
}

#[derive(Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "api.ts"))]
pub struct StationName {
    id: i64,
    name: String,
}

#[derive(Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "api.ts"))]
pub struct TeamDetails {
    id: i64,
    name: String,
    members: Vec<Person>,
    /// Links nobody used yet. Only for those who may invite.
    invitations: Vec<Invitation>,
}

#[derive(Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "api.ts"))]
pub struct Person {
    /// Of the membership, not of the account.
    id: i64,
    user_id: i64,
    name: String,
    email: String,
    role: Role,
}

#[laravel::input(fills = Team)]
#[validate(authenticated)]
pub struct TeamInput {
    #[validate(required, max_length(100))]
    name: String,
}

#[laravel::input(fills = Member)]
#[validate(authenticated)]
pub struct EditMember {
    #[validate(required)]
    role: Role,
}

/// Every team of an account, by name, with its stations.
pub async fn memberships(user_id: i64) -> laravel::Result<Vec<Membership>> {
    let mut teams = Vec::new();
    for member in Member::query().filter(Member::user_id.eq(user_id)).get().await? {
        let team = Team::find_or_fail(member.team_id).await?;
        let stations = Station::query().filter(Station::team_id.eq(team.id)).order_by(Station::id.asc()).get().await?;
        let stations = stations.into_iter().map(|station| StationName { id: station.id, name: station.name }).collect();
        teams.push(Membership { id: team.id, name: team.name, role: member.role, stations });
    }
    teams.sort_by_key(|team| (team.name.to_lowercase(), team.id));
    Ok(teams)
}

pub async fn index(user: Authenticated<User>) -> laravel::Result<Json<Vec<Membership>>> {
    Ok(Json(memberships(user.id).await?))
}

pub async fn store(user: Authenticated<User>, Valid(input): Valid<TeamInput>) -> laravel::Result<Created<Team>> {
    let team = create!(Team { ..input }).await?;
    create!(Member { team_id: team.id, user_id: user.id, role: Role::Owner }).await?;
    Ok(Created(team))
}

pub async fn show(user: Authenticated<User>, team: Team) -> laravel::Result<Json<TeamDetails>> {
    let mut members = Vec::new();
    for member in Member::query().filter(Member::team_id.eq(team.id)).get().await? {
        let person = User::find_or_fail(member.user_id).await?;
        let User { name, email, .. } = person;
        members.push(Person { id: member.id, user_id: member.user_id, name, email, role: member.role });
    }
    members.sort_by_key(|person| (person.role as u8, person.name.to_lowercase()));
    let mine = my_role(&user, &team).await?;
    let mut invitations = Vec::new();
    if mine.includes(Role::Admin) {
        let pending = Invitation::team_id.eq(team.id) & Invitation::expires_at.gt(crate::audience::now());
        invitations = Invitation::query().filter(pending).order_by(Invitation::id.desc()).get().await?;
    }
    Ok(Json(TeamDetails { id: team.id, name: team.name, members, invitations }))
}

pub async fn update(mut team: Team, Valid(input): Valid<TeamInput>) -> laravel::Result<Json<Team>> {
    update!(team { ..input }).await?;
    Ok(Json(team))
}

/// Its stations go with it.
pub async fn destroy(channels: Inject<Channels>, team: Team) -> laravel::Result<NoContent> {
    accounts::delete_team(team, &channels).await?;
    Ok(NoContent)
}

pub async fn update_member(
    user: Authenticated<User>,
    team: Team,
    mut member: Member,
    Valid(input): Valid<EditMember>,
) -> laravel::Result<NoContent> {
    if member.role == Role::Owner || input.role == Role::Owner {
        only_an_owner(&user, &team).await?;
    }
    if member.role == Role::Owner && input.role != Role::Owner {
        someone_else_owns(&team, &member).await?;
    }
    update!(member { ..input }).await?;
    Ok(NoContent)
}

pub async fn destroy_member(user: Authenticated<User>, team: Team, member: Member) -> laravel::Result<NoContent> {
    if member.role == Role::Owner {
        only_an_owner(&user, &team).await?;
    }
    remove(&team, member).await
}

/// Leave a team.
pub async fn leave(user: Authenticated<User>, team: Team) -> laravel::Result<NoContent> {
    let member = Member::of(team.id, user.id).await?.ok_or_else(|| laravel::abort(404))?;
    remove(&team, member).await
}

async fn remove(team: &Team, member: Member) -> laravel::Result<NoContent> {
    if member.role == Role::Owner {
        someone_else_owns(team, &member).await?;
    }
    member.delete().await?;
    Ok(NoContent)
}

/// An administrator does not decide who owns the team.
pub async fn only_an_owner(user: &User, team: &Team) -> laravel::Result<()> {
    if my_role(user, team).await? != Role::Owner {
        return Err(laravel::abort_with(403, "Only an owner of the team can do this."));
    }
    Ok(())
}

async fn someone_else_owns(team: &Team, member: &Member) -> laravel::Result<()> {
    let others = Member::team_id.eq(team.id) & Member::role.eq(Role::Owner) & Member::id.ne(member.id);
    if !Member::query().filter(others).exists().await? {
        return Err(laravel::abort_with(409, "A team always has an owner: choose another one first."));
    }
    Ok(())
}

async fn my_role(user: &User, team: &Team) -> laravel::Result<Role> {
    Ok(Member::of(team.id, user.id).await?.ok_or_else(|| laravel::abort(404))?.role)
}

/// Lets the members of the team of the `{station}` through, if their role is enough.
#[middleware]
pub async fn station_member(
    user: Authenticated<User>,
    station: Station,
    request: Request,
    next: Next,
    needed: Role,
) -> laravel::Result<Response> {
    check(&user, station.team_id, needed).await?;
    Ok(next.run(request).await)
}

/// The same for a `{team}`.
#[middleware]
pub async fn team_member(
    user: Authenticated<User>,
    team: Team,
    request: Request,
    next: Next,
    needed: Role,
) -> laravel::Result<Response> {
    check(&user, team.id, needed).await?;
    Ok(next.run(request).await)
}

async fn check(user: &User, team_id: i64, needed: Role) -> laravel::Result<()> {
    // As if it did not exist: that it does is nobody else's business.
    let member = Member::of(team_id, user.id).await?.ok_or_else(|| laravel::abort(404))?;
    if !member.role.includes(needed) {
        return Err(laravel::abort_with(403, "Your role in this team does not allow this."));
    }
    Ok(())
}
