// SPDX-License-Identifier: AGPL-3.0-only
//! Links that let someone into a team: they work once, for a week.

use super::auth::Session;
use super::registration::who_registers;
use super::teams::only_an_owner;
use crate::accounts::{self, NewAccount};
use crate::audience::now;
use crate::mail;
use crate::models::{Invitation, Member, Registration, Role, Team, User};
use crate::tokens::{hash, new_token};
use laravel::auth::{Auth, Authenticated};
use laravel::hash::Password;
use laravel::http::{Created, NoContent};
use laravel::model::create;
use laravel::prelude::*;
use laravel::rate_limit::Limit;
use serde::Serialize;

const VALID_FOR: i64 = 7 * 86_400;

#[laravel::input]
#[validate(authenticated)]
pub struct NewInvitation {
    #[validate(required)]
    role: Role,
    /// Sent there too, when the server sends e-mails.
    #[transform(lowercase)]
    #[validate(email, max_length(255))]
    email: Option<String>,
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
    /// Where it was sent.
    email: Option<String>,
    /// Whether someone without account may create one.
    registers: bool,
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
    if input.email.is_some() {
        if !mail::enabled() {
            return Err(laravel::abort_with(409, "This server does not send e-mails."));
        }
        laravel::rate_limit::attempt(&format!("invitations:{}", user.id), Limit::per_hour(20)).await??;
    }
    let token = new_token();
    let NewInvitation { role, email } = input;
    let expires_at = now() + VALID_FOR;
    let invitation =
        create!(Invitation { team_id: team.id, role, email: &email, token: hash(&token), expires_at }).await?;
    if let Some(email) = email {
        let message = mail::invitation(&user.name, &team.name, role, &mail::link("invitation", &token));
        if let Err(error) = laravel::mail::to(email).send(message).await {
            tracing::warn!(%error, "invitation not sent");
            invitation.delete().await?;
            return Err(laravel::abort_with(
                503,
                "The e-mail did not leave. Check the address, or send the link yourself.",
            ));
        }
    }
    Ok(Created(InvitationLink { invitation, token }))
}

pub async fn destroy(invitation: Invitation) -> laravel::Result<NoContent> {
    invitation.delete().await?;
    Ok(NoContent)
}

pub async fn show(Params(token): Params<String>) -> laravel::Result<Json<Invited>> {
    let invitation = find(&token).await?;
    let team = Team::find_or_fail(invitation.team_id).await?;
    let Invitation { role, expires_at, email, .. } = invitation;
    let registers = who_registers().await? != Registration::Closed;
    Ok(Json(Invited { team: team.name, role, expires_at, email, registers }))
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
    if who_registers().await? == Registration::Closed {
        return Err(laravel::abort_with(403, "This server does not accept new accounts."));
    }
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
