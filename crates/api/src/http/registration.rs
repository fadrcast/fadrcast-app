// SPDX-License-Identifier: AGPL-3.0-only
//! Creating an account and choosing a new password, with a link sent by e-mail.

use super::auth::Session;
use crate::accounts::{self, NewAccount};
use crate::audience::now;
use crate::mail;
use crate::models::{EmailLink, Installation, Purpose, Registration, User};
use crate::tokens::{hash, new_token};
use laravel::auth::Auth;
use laravel::hash::Password;
use laravel::http::NoContent;
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::rate_limit::{self, Limit};
use serde::Serialize;

const VALID_FOR: i64 = 3600;

#[laravel::input]
#[validate(anyone)]
pub struct Address {
    #[transform(lowercase)]
    #[validate(required, email, max_length(255))]
    email: String,
}

#[laravel::input]
#[validate(anyone)]
pub struct Newcomer {
    #[validate(required, max_length(100))]
    name: String,
    #[validate(required, min_length(10))]
    password: Password,
}

#[laravel::input]
#[validate(anyone)]
pub struct NewPassword {
    #[validate(required, min_length(10))]
    password: Password,
}

/// What a link received by e-mail is for.
#[derive(Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "api.ts"))]
pub struct Link {
    purpose: Purpose,
    email: String,
}

/// Always the same answer: nobody learns here who has an account.
pub async fn ask_account(Valid(form): Valid<Address>) -> laravel::Result<NoContent> {
    if who_registers().await? != Registration::Open {
        return Err(laravel::abort_with(403, "This server does not accept new accounts."));
    }
    if spend(&form.email).await? {
        let message = if account_of(&form.email).await?.is_some() {
            mail::already_registered(&mail::home())
        } else {
            mail::confirm_address(&mail::link("link", &create_link(Purpose::Account, &form.email).await?))
        };
        mail::send_later(form.email, message);
    }
    Ok(NoContent)
}

pub async fn ask_password(Valid(form): Valid<Address>) -> laravel::Result<NoContent> {
    if mail::enabled() && spend(&form.email).await? && account_of(&form.email).await?.is_some() {
        let link = mail::link("link", &create_link(Purpose::Password, &form.email).await?);
        mail::send_later(form.email, mail::new_password(&link));
    }
    Ok(NoContent)
}

pub async fn show(Params(token): Params<String>) -> laravel::Result<Json<Link>> {
    let EmailLink { purpose, email, .. } = find(&token).await?;
    Ok(Json(Link { purpose, email }))
}

pub async fn create_account(
    auth: Auth<User>,
    Params(token): Params<String>,
    Valid(form): Valid<Newcomer>,
) -> laravel::Result<Json<Session>> {
    let link = find(&token).await?;
    // Closed since the e-mail left, or the address got its account in another way.
    if link.purpose != Purpose::Account
        || who_registers().await? != Registration::Open
        || account_of(&link.email).await?.is_some()
    {
        return Err(gone());
    }
    let Newcomer { name, password } = form;
    let email = link.email.clone();
    spend_link(link).await?;
    let user = accounts::create(NewAccount { name, email, password, is_admin: false }).await?;
    auth.login(&user).await?;
    Session::of(user).await.map(Json)
}

/// The other devices are signed out: sessions depend on the password.
pub async fn choose_password(
    auth: Auth<User>,
    Params(token): Params<String>,
    Valid(form): Valid<NewPassword>,
) -> laravel::Result<Json<Session>> {
    let link = find(&token).await?;
    let user = account_of(&link.email).await?.filter(|_| link.purpose == Purpose::Password);
    let mut user = user.ok_or_else(gone)?;
    spend_link(link).await?;
    update!(user { password: form.password }).await?;
    auth.login(&user).await?;
    Session::of(user).await.map(Json)
}

/// Who may create an account at this time: an address cannot be checked without e-mails.
pub async fn who_registers() -> laravel::Result<Registration> {
    match Installation::current().await?.registration {
        Registration::Open if !mail::enabled() => Ok(Registration::Invitation),
        registration => Ok(registration),
    }
}

/// Whether one more e-mail may go to this address: a form must not flood the inbox of someone.
async fn spend(email: &str) -> laravel::Result<bool> {
    Ok(rate_limit::attempt(&format!("email:{email}"), Limit::per_hour(3)).await?.is_ok())
}

async fn account_of(email: &str) -> laravel::Result<Option<User>> {
    User::query().filter(User::email.eq(email)).first().await
}

/// The last link asked for is the only one that works.
async fn create_link(purpose: Purpose, email: &str) -> laravel::Result<String> {
    let useless = EmailLink::expires_at.lt(now()) | (EmailLink::email.eq(email) & EmailLink::purpose.eq(purpose));
    EmailLink::query().filter(useless).delete().await?;
    let token = new_token();
    create!(EmailLink { purpose, email, token: hash(&token), expires_at: now() + VALID_FOR }).await?;
    Ok(token)
}

async fn find(token: &str) -> laravel::Result<EmailLink> {
    let valid = EmailLink::token.eq(hash(token)) & EmailLink::expires_at.gt(now());
    EmailLink::query().filter(valid).first().await?.ok_or_else(gone)
}

/// Whoever deletes it is the only one it serves.
async fn spend_link(link: EmailLink) -> laravel::Result<()> {
    if EmailLink::query().filter(EmailLink::id.eq(link.id)).delete().await? == 0 {
        return Err(gone());
    }
    Ok(())
}

fn gone() -> laravel::Error {
    laravel::abort_with(404, "This link was used or is too old. Ask for another one.")
}
