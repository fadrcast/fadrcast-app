// SPDX-License-Identifier: AGPL-3.0-only
use crate::accounts::{self, NewAccount};
use crate::channels::Channels;
use crate::mail;
use crate::models::User;
use laravel::auth::Authenticated;
use laravel::hash::Password;
use laravel::http::{Created, NoContent};
use laravel::model::update;
use laravel::prelude::*;
use laravel::validation::Sometimes;

#[laravel::input]
#[validate(authenticated)]
pub struct NewUser {
    #[validate(required, max_length(100))]
    name: String,
    #[transform(lowercase)]
    #[validate(required, email, max_length(255), unique(User::email))]
    email: String,
    #[validate(required, min_length(10))]
    password: Password,
    #[serde(default)]
    is_admin: bool,
}

#[laravel::input(fills = User)]
#[validate(authenticated)]
pub struct EditUser {
    #[validate(required, max_length(100))]
    name: Sometimes<String>,
    #[transform(lowercase)]
    #[validate(required, email, max_length(255), unique(User::email, ignore = route("user")))]
    email: Sometimes<String>,
    #[validate(required, min_length(10))]
    password: Sometimes<Password>,
    is_admin: Sometimes<bool>,
}

pub async fn index() -> laravel::Result<Json<Vec<User>>> {
    Ok(Json(User::query().order_by(User::name.asc()).get().await?))
}

pub async fn store(me: Authenticated<User>, Valid(input): Valid<NewUser>) -> laravel::Result<Created<User>> {
    let NewUser { name, email, password, is_admin } = input;
    let user = accounts::create(NewAccount { name, email, password, is_admin }).await?;
    tracing::info!(by = me.id, account = user.id, is_admin, "account created by an administrator");
    Ok(Created(user))
}

/// Whoever changes how someone signs in can take their place: the log keeps it, and the account is told.
pub async fn update(
    me: Authenticated<User>,
    mut user: User,
    Valid(input): Valid<EditUser>,
) -> laravel::Result<Json<User>> {
    // There is always an administrator: the one who is doing this.
    if me.id == user.id && matches!(input.is_admin, Sometimes::Present(false)) {
        return Err(laravel::abort_with(409, "You cannot remove your own administrator role."));
    }
    let password = matches!(input.password, Sometimes::Present(_));
    let (email, is_admin) = (user.email.clone(), user.is_admin);
    update!(user { ..input }).await?;
    let (new_email, new_role) = (user.email != email, user.is_admin != is_admin);
    if password || new_email || new_role {
        // Numbers only: names and addresses stay out of the log.
        let (by, account, is_admin) = (me.id, user.id, user.is_admin);
        tracing::info!(by, account, password, email = new_email, is_admin, "account changed by an administrator");
    }
    if (password || new_email) && mail::enabled() {
        // To the address it had: the new one may belong to someone else.
        mail::send_later(email, mail::account_changed(&me.name, password, new_email));
    }
    Ok(Json(user))
}

/// The teams where nobody else is left go with it.
pub async fn destroy(me: Authenticated<User>, channels: Inject<Channels>, user: User) -> laravel::Result<NoContent> {
    if me.id == user.id {
        return Err(laravel::abort_with(409, "You cannot delete your own account."));
    }
    let account = user.id;
    accounts::delete(user, &channels).await?;
    tracing::info!(by = me.id, account, "account deleted by an administrator");
    Ok(NoContent)
}
