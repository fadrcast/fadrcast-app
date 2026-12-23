// SPDX-License-Identifier: AGPL-3.0-only
use crate::models::{Role, User};
use laravel::auth::{Auth, Authenticated};
use laravel::hash::Password;
use laravel::http::{Next, NoContent, Request, Response, middleware};
use laravel::model::create;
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

pub async fn session(auth: Auth<User>) -> laravel::Result<Json<Session>> {
    let user = auth.user().await?;
    let setup = user.is_none() && nobody_yet().await?;
    Ok(Json(Session { user, setup }))
}

pub async fn login(auth: Auth<User>, Valid(form): Valid<Login>) -> laravel::Result<Json<Session>> {
    let attempt = auth.attempt(&form.email, &form.password).remember(form.remember);
    let user = attempt.throttle(Limit::per_minute(5)).await?;
    Ok(Json(Session { user: Some(user), setup: false }))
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
    let user = create!(User { name: form.name, email: form.email, password: form.password, role: Role::Admin }).await?;
    auth.login(&user).await?;
    Ok(Json(Session { user: Some(user), setup: false }))
}

pub async fn change_password(auth: Auth<User>, Valid(form): Valid<ChangePassword>) -> laravel::Result<NoContent> {
    auth.update_password(&form.password).await?;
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

/// Lets administrators only through.
#[middleware]
pub async fn admins_only(user: Authenticated<User>, request: Request, next: Next) -> laravel::Result<Response> {
    if user.role != Role::Admin {
        return Err(laravel::abort_with(403, "Only an administrator can do this."));
    }
    Ok(next.run(request).await)
}
