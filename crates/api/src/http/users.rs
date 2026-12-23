// SPDX-License-Identifier: AGPL-3.0-only
use crate::accounts::{self, NewAccount};
use crate::channels::Channels;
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

pub async fn store(Valid(input): Valid<NewUser>) -> laravel::Result<Created<User>> {
    let NewUser { name, email, password, is_admin } = input;
    Ok(Created(accounts::create(NewAccount { name, email, password, is_admin }).await?))
}

pub async fn update(
    me: Authenticated<User>,
    mut user: User,
    Valid(input): Valid<EditUser>,
) -> laravel::Result<Json<User>> {
    // There is always an administrator: the one who is doing this.
    if me.id == user.id && matches!(input.is_admin, Sometimes::Present(false)) {
        return Err(laravel::abort_with(409, "You cannot remove your own administrator role."));
    }
    update!(user { ..input }).await?;
    Ok(Json(user))
}

/// The teams where nobody else is left go with it.
pub async fn destroy(me: Authenticated<User>, channels: Inject<Channels>, user: User) -> laravel::Result<NoContent> {
    if me.id == user.id {
        return Err(laravel::abort_with(409, "You cannot delete your own account."));
    }
    accounts::delete(user, &channels).await?;
    Ok(NoContent)
}
