// SPDX-License-Identifier: AGPL-3.0-only
use super::registration::who_registers;
use super::teams::{Membership, memberships};
use crate::accounts::{self, NewAccount};
use crate::channels::Channels;
use crate::mail;
use crate::models::{Registration, User};
use laravel::auth::{Auth, Authenticated};
use laravel::hash::Password;
use laravel::http::{Next, NoContent, Request, Response, middleware};
use laravel::prelude::*;
use laravel::rate_limit::Limit;
use laravel::validation::invalid;
use serde::Serialize;
use std::sync::OnceLock;

/// Who is signed in, for the interface to know what to show.
#[derive(Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "api.ts"))]
pub struct Session {
    user: Option<User>,
    /// Nobody has an account yet: the first administrator is to be created.
    setup: bool,
    teams: Vec<Membership>,
    /// Who may create an account.
    registration: Registration,
    /// Whether the server sends e-mails.
    mail: bool,
    /// Of Fadrcast.
    version: &'static str,
}

impl Session {
    async fn guest() -> laravel::Result<Self> {
        let (registration, mail) = (who_registers().await?, mail::enabled());
        Ok(Self { user: None, setup: false, teams: Vec::new(), registration, mail, version: env!("CARGO_PKG_VERSION") })
    }

    pub async fn of(user: User) -> laravel::Result<Self> {
        Ok(Self { teams: memberships(user.id).await?, user: Some(user), ..Self::guest().await? })
    }
}

#[laravel::input]
#[validate(anyone)]
pub struct Login {
    #[transform(lowercase)]
    #[validate(required, email)]
    email: String,
    #[validate(required)]
    password: Password,
    #[serde(default)]
    remember: bool,
}

#[laravel::input]
#[validate(anyone)]
pub struct Setup {
    /// Shown in the log of the server.
    #[validate(required)]
    code: String,
    #[validate(required, max_length(100))]
    name: String,
    #[transform(lowercase)]
    #[validate(required, email, max_length(255))]
    email: String,
    #[validate(required, min_length(10))]
    password: Password,
}

#[laravel::input]
#[validate(authenticated)]
pub struct ChangePassword {
    #[validate(required, current_password)]
    current_password: Password,
    #[validate(required, min_length(10))]
    password: Password,
}

#[laravel::input]
#[validate(authenticated)]
pub struct DeleteAccount {
    #[validate(required, current_password)]
    current_password: Password,
}

pub async fn session(auth: Auth<User>) -> laravel::Result<Json<Session>> {
    match auth.user().await? {
        Some(user) => Session::of(user).await.map(Json),
        None => Ok(Json(Session { setup: nobody_yet().await?, ..Session::guest().await? })),
    }
}

pub async fn login(auth: Auth<User>, Valid(form): Valid<Login>) -> laravel::Result<Json<Session>> {
    let attempt = auth.attempt(&form.email, &form.password).remember(form.remember);
    let user = attempt.throttle(Limit::per_minute(5)).await?;
    Session::of(user).await.map(Json)
}

pub async fn logout(auth: Auth<User>) -> laravel::Result<NoContent> {
    auth.logout_current_device().await?;
    Ok(NoContent)
}

/// Create the first administrator. The code proves that they have access to the server.
pub async fn setup(auth: Auth<User>, Valid(form): Valid<Setup>) -> laravel::Result<Json<Session>> {
    if !nobody_yet().await? {
        return Err(laravel::abort_with(409, "The first administrator already exists."));
    }
    laravel::rate_limit::attempt("setup", Limit::per_minute(5)).await??;
    if form.code.trim() != setup_code() {
        invalid!(code => "This is not the code shown in the log of the server.");
    }
    let Setup { name, email, password, .. } = form;
    let user = accounts::create(NewAccount { name, email, password, is_admin: true }).await?;
    auth.login(&user).await?;
    Session::of(user).await.map(Json)
}

pub async fn change_password(auth: Auth<User>, Valid(form): Valid<ChangePassword>) -> laravel::Result<NoContent> {
    auth.update_password(&form.password).await?;
    Ok(NoContent)
}

/// Delete one's own account, with the teams where nobody else is left.
pub async fn destroy(
    auth: Auth<User>,
    user: Authenticated<User>,
    channels: Inject<Channels>,
    Valid(_): Valid<DeleteAccount>,
) -> laravel::Result<NoContent> {
    let others = User::is_admin.eq(true) & User::id.ne(user.id);
    if user.is_admin && !User::query().filter(others).exists().await? {
        return Err(laravel::abort_with(409, "Nobody else manages this server: choose another administrator first."));
    }
    accounts::delete(User::find_or_fail(user.id).await?, &channels).await?;
    auth.logout_current_device().await?;
    Ok(NoContent)
}

pub async fn nobody_yet() -> laravel::Result<bool> {
    Ok(User::query().count().await? == 0)
}

/// The same until the server restarts.
pub fn setup_code() -> &'static str {
    static CODE: OnceLock<String> = OnceLock::new();
    CODE.get_or_init(|| laravel::str::random(12))
}

/// Lets the administrators of the server only through.
#[middleware]
pub async fn admins_only(user: Authenticated<User>, request: Request, next: Next) -> laravel::Result<Response> {
    if !user.is_admin {
        return Err(laravel::abort_with(403, "Only an administrator of the server can do this."));
    }
    Ok(next.run(request).await)
}
