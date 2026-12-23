// SPDX-License-Identifier: AGPL-3.0-only
use crate::models::{Role, User};
use laravel::auth::Authenticated;
use laravel::hash::Password;
use laravel::http::{Created, NoContent};
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::validation::Sometimes;

#[laravel::input(fills = User)]
#[validate(authenticated)]
pub struct NewUser {
    #[validate(required, max_length(100))]
    name: String,
    #[transform(lowercase)]
    #[validate(required, email, max_length(255), unique(User::email))]
    email: String,
    #[validate(required, min_length(10))]
    password: Password,
    #[validate(required)]
    role: Role,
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
    role: Sometimes<Role>,
}

pub async fn index() -> laravel::Result<Json<Vec<User>>> {
    Ok(Json(User::query().order_by(User::name.asc()).get().await?))
}

pub async fn store(Valid(input): Valid<NewUser>) -> laravel::Result<Created<User>> {
    Ok(Created(create!(User { ..input }).await?))
}

pub async fn update(
    me: Authenticated<User>,
    mut user: User,
    Valid(input): Valid<EditUser>,
) -> laravel::Result<Json<User>> {
    // There is always an administrator: the one who is doing this.
    if me.id == user.id && matches!(input.role, Sometimes::Present(role) if role != Role::Admin) {
        return Err(laravel::abort_with(409, "You cannot remove your own administrator role."));
    }
    update!(user { ..input }).await?;
    Ok(Json(user))
}

pub async fn destroy(me: Authenticated<User>, user: User) -> laravel::Result<NoContent> {
    if me.id == user.id {
        return Err(laravel::abort_with(409, "You cannot delete your own account."));
    }
    user.delete().await?;
    Ok(NoContent)
}
