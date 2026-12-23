// SPDX-License-Identifier: AGPL-3.0-only
//! Links that let someone into a team: they work once, for a week.

use super::auth::Session;
use super::teams::only_an_owner;
use crate::accounts::{self, NewAccount};
use crate::audience::now;
use crate::models::{Invitation, Member, Role, Team, User};
use laravel::auth::{Auth, Authenticated};
use laravel::hash::Password;
use laravel::http::{Created, NoContent};
use laravel::model::create;
use laravel::prelude::*;
use serde::Serialize;
use sha2::{Digest, Sha256};

const VALID_FOR: i64 = 7 * 86_400;

#[laravel::input]
#[validate(authenticated)]
pub struct NewInvitation {
    #[validate(required)]
    role: Role,
}

#[derive(Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "api.ts"))]
pub struct InvitationLink {
    #[serde(flatten)]
    invitation: Invitation,
    /// The secret part of the link: it is never shown again.
    token: String,
}

/// What someone who follows the link sees before accepting.
#[derive(Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "api.ts"))]
pub struct Invited {
    team: String,
    role: Role,
    expires_at: i64,
}

#[laravel::input]
#[validate(anyone)]
pub struct Join {
    #[validate(required, max_length(100))]
    name: String,
    #[transform(lowercase)]
    #[validate(required, email, max_length(255), unique(User::email))]
    email: String,
    #[validate(required, min_length(10))]
    password: Password,
}

pub async fn store(
    user: Authenticated<User>,
    team: Team,
    Valid(input): Valid<NewInvitation>,
) -> laravel::Result<Created<InvitationLink>> {
    if input.role == Role::Owner {
        only_an_owner(&user, &team).await?;
    }
    let token = laravel::str::random(40);
    let invitation =
        create!(Invitation { team_id: team.id, role: input.role, token: hash(&token), expires_at: now() + VALID_FOR })
            .await?;
    Ok(Created(InvitationLink { invitation, token }))
}

pub async fn destroy(invitation: Invitation) -> laravel::Result<NoContent> {
    invitation.delete().await?;
    Ok(NoContent)
}

pub async fn show(Params(token): Params<String>) -> laravel::Result<Json<Invited>> {
    let invitation = find(&token).await?;
    let team = Team::find_or_fail(invitation.team_id).await?;
    Ok(Json(Invited { team: team.name, role: invitation.role, expires_at: invitation.expires_at }))
}

/// Join the team with the account that is signed in.
pub async fn accept(user: Authenticated<User>, Params(token): Params<String>) -> laravel::Result<NoContent> {
    join(&user, find(&token).await?).await?;
    Ok(NoContent)
}

/// Create an account and join the team with it.
pub async fn register(
    auth: Auth<User>,
    Params(token): Params<String>,
    Valid(input): Valid<Join>,
) -> laravel::Result<Json<Session>> {
    let invitation = find(&token).await?;
    let Join { name, email, password } = input;
    let user = accounts::create(NewAccount { name, email, password, is_admin: false }).await?;
    join(&user, invitation).await?;
    auth.login(&user).await?;
    Session::of(user).await.map(Json)
}

async fn join(user: &User, invitation: Invitation) -> laravel::Result<()> {
    if Member::of(invitation.team_id, user.id).await?.is_some() {
        return Err(laravel::abort_with(409, "You are already in this team."));
    }
    let (team_id, role) = (invitation.team_id, invitation.role);
    laravel::db::transaction(async |_| {
        // Whoever deletes it is the only one it lets in.
        if Invitation::query().filter(Invitation::id.eq(invitation.id)).delete().await? == 0 {
            return Err(gone());
        }
        create!(Member { team_id, user_id: user.id, role }).await?;
        Ok(())
    })
    .await
}

async fn find(token: &str) -> laravel::Result<Invitation> {
    let valid = Invitation::token.eq(hash(token)) & Invitation::expires_at.gt(now());
    Invitation::query().filter(valid).first().await?.ok_or_else(gone)
}

fn gone() -> laravel::Error {
    laravel::abort_with(404, "This invitation was used, removed or is too old. Ask for another one.")
}

fn hash(token: &str) -> String {
    Sha256::digest(token.as_bytes()).iter().map(|byte| format!("{byte:02x}")).collect()
}
