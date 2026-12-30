// SPDX-License-Identifier: AGPL-3.0-only
use crate::accounts::{self, NewAccount};
use crate::config::Radio;
use crate::models::User;
use crate::radio::stopping;
use fadrcast_engine::standby::stand_by;
use laravel::config::Section;
use laravel::config::app::App;
use laravel::console::{Console, command};
use laravel::db;
use laravel::model::update;

/// Write the configuration file of Icecast.
#[command("icecast:config")]
pub async fn icecast_config(radio: Section<Radio>, app: Section<App>, console: &mut Console) -> laravel::Result<()> {
    let file = radio.icecast_file(&app);
    let mut icecast = radio.icecast_server(&app)?;
    // Before the first start, there is no database yet. Only this column: the others may come with this version.
    let mounts = db::query!("SELECT mount FROM stations ORDER BY id").select_as::<(String,)>().await;
    icecast.sheltered = mounts.unwrap_or_default().into_iter().map(|(mount,)| mount).collect();
    icecast.write_xml(&file)?;
    // Icecast refuses to start without the folder of its files.
    std::fs::create_dir_all(radio.icecast_files(&app))?;
    console.success(format!("{} written. Restart Icecast to apply it.", file.display()));
    Ok(())
}

/// Keep listeners connected while the server is stopped or updated. Runs next to it, for as long as it does.
#[command("standby")]
pub async fn standby(radio: Section<Radio>, app: Section<App>) -> laravel::Result<()> {
    let stopping = async {
        let _ = stopping().await;
    };
    stand_by(radio.icecast()?, radio.shelter(&app), stopping).await;
    Ok(())
}

/// Give the first station a folder of its own, if it still has the whole music folder.
#[command("media:move")]
pub async fn move_media(radio: Section<Radio>, app: Section<App>) -> laravel::Result<()> {
    let media = radio.media(&app);
    crate::stations::move_in(&media)
        .await
        .map_err(|error| laravel::Error::msg(format!("the first station keeps the whole {}: {error}", media.display())))
}

/// Write a copy of the database, even while the server runs.
#[command("backup")]
pub async fn backup(
    /// File to create.
    file: String,
    console: &mut Console,
) -> laravel::Result<()> {
    let file = std::path::absolute(file)?;
    if file.exists() {
        return Err(laravel::Error::msg(format!("{} already exists", file.display())));
    }
    crate::backup::copy_to(&file).await?;
    console.success(format!("{} written.", file.display()));
    Ok(())
}

/// Create an administrator of the server, or give an account a new password.
#[command("admin:password")]
pub async fn admin_password(
    /// E-mail address of the account.
    email: String,
    console: &mut Console,
) -> laravel::Result<()> {
    let email = email.trim().to_lowercase();
    let password = laravel::str::random(20);
    if let Some(mut user) = User::query().filter(User::email.eq(&email)).first().await? {
        update!(user { password: &password }).await?;
    } else {
        if !email.contains('@') {
            return Err(laravel::Error::msg(format!("{email} is not an e-mail address")));
        }
        let (name, password) = (email.clone(), password.clone().into());
        accounts::create(NewAccount { name, email: email.clone(), password, is_admin: true }).await?;
    }
    console.success(format!("Password of {email}: {password}"));
    Ok(())
}
