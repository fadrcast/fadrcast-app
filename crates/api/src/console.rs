// SPDX-License-Identifier: AGPL-3.0-only
use crate::config::Radio;
use crate::models::{Role, User};
use laravel::config::Section;
use laravel::config::app::App;
use laravel::console::{Console, command};
use laravel::model::{create, update};

/// Write the configuration file of Icecast.
#[command("icecast:config")]
pub async fn icecast_config(radio: Section<Radio>, app: Section<App>, console: &mut Console) -> laravel::Result<()> {
    let file = radio.icecast_file(&app);
    radio.icecast()?.write_xml(&file)?;
    console.success(format!("{} written. Restart Icecast to apply it.", file.display()));
    Ok(())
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

/// Create an administrator, or give an account a new password.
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
        create!(User { name: &email, email: &email, password: &password, role: Role::Admin }).await?;
    }
    console.success(format!("Password of {email}: {password}"));
    Ok(())
}
