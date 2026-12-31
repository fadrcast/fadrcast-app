// SPDX-License-Identifier: AGPL-3.0-only
use app::testing::{User, admin, create, create_with_mail, station, stranger};
use laravel::mail::{self, Message};
use laravel::testing::prelude::*;
use std::time::Duration;

/// Sent after the answer: it may take a moment.
async fn sent(mail: &mail::MailFake, to: &str, word: &str) -> String {
    for _ in 0..200 {
        let found = std::cell::RefCell::new(None);
        for email in mail.sent::<Message>() {
            if email.has_to(to) && email.subject().contains(word) {
                found.replace(email.text().map(str::to_owned));
            }
        }
        if let Some(text) = found.into_inner() {
            return text;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    panic!("no e-mail about `{word}` for {to}");
}

/// The secret part of the link of an e-mail.
fn token(text: &str) -> &str {
    text.split_once('#').expect("a link").1.split_whitespace().next().expect("a token")
}

async fn open(app: &Application, to: &str) -> laravel::Result<()> {
    let boss = admin().await?;
    app.patch("/api/server").acting_as(&boss).json(json!({ "registration": to })).await.assert_ok();
    Ok(())
}

#[laravel::test(app = create_with_mail)]
async fn someone_signs_up_with_their_address(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();
    station().await?;
    let ask = json!({ "email": "Camille@Example.com" });
    app.post("/api/registrations").json(&ask).await.assert_forbidden();
    open(&app, "open").await?;
    app.post("/api/registrations").json(&ask).await.assert_no_content();
    let text = sent(&mail, "camille@example.com", "compte").await;
    assert!(text.contains("https://radio.test/link#"), "{text}");

    let link = format!("/api/links/{}", token(&text));
    app.get(&link).await.assert_ok().assert_json(json!({ "purpose": "account", "email": "camille@example.com" }));
    let me = json!({ "name": "Camille", "password": "a long password" });
    app.post(format!("{link}/password")).json(&me).await.assert_not_found();
    app.post(format!("{link}/account")).json(&me).await.assert_ok();
    app.post(format!("{link}/account")).json(&me).await.assert_not_found();
    let camille = User::query().filter(User::email.eq("camille@example.com")).first_or_fail().await?;
    assert!(!camille.is_admin);
    // Their own team, where they open a station.
    let teams = app.get("/api/teams").acting_as(&camille).await;
    let team = teams.json()[0]["id"].clone();
    let radio = json!({ "name": "Radio Camille", "timezone": "Europe/Paris" });
    app.post(format!("/api/teams/{team}/stations")).acting_as(&camille).json(radio).await.assert_created();

    // The same answer for an address that has an account: only its owner learns it.
    app.post("/api/registrations").json(&ask).await.assert_no_content();
    assert!(!sent(&mail, "camille@example.com", "déjà").await.contains('#'));
    Ok(())
}

#[laravel::test(app = create_with_mail)]
async fn a_forgotten_password_is_replaced(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();
    let user = stranger().await?;
    for email in [&user.email, "nobody@example.com"] {
        app.post("/api/password/forgotten").json(json!({ "email": email })).await.assert_no_content();
    }
    let text = sent(&mail, &user.email, "mot de passe").await;
    let link = format!("/api/links/{}/password", token(&text));
    app.post(&link).json(json!({ "password": "short" })).await.assert_unprocessable();
    app.post(&link).json(json!({ "password": "another long password" })).await.assert_ok();
    app.post(&link).json(json!({ "password": "another long password" })).await.assert_not_found();
    let login = |password: &str| json!({ "email": user.email, "password": password });
    app.post("/api/session").json(login("a long password")).await.assert_unprocessable();
    app.post("/api/session").json(login("another long password")).await.assert_ok();
    mail.assert_sent_times::<Message>(1);
    Ok(())
}

#[laravel::test(app = create_with_mail)]
async fn an_invitation_travels_by_email(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();
    let boss = admin().await?;
    let invite = json!({ "role": "editor", "email": "camille@example.com" });
    app.post("/api/teams/1/invitations").acting_as(&boss).json(invite).await.assert_created();
    let text = sent(&mail, "camille@example.com", "Invitation").await;
    let link = format!("/api/invitations/{}", token(&text));
    app.get(&link).await.assert_ok().assert_json(json!({ "email": "camille@example.com", "registers": false }));
    // Closed: an invitation is only for those who have an account.
    let me = json!({ "name": "Camille", "email": "camille@example.com", "password": "a long password" });
    app.post(format!("{link}/account")).json(&me).await.assert_forbidden();
    open(&app, "invitation").await?;
    app.post(format!("{link}/account")).json(&me).await.assert_ok();
    Ok(())
}

#[laravel::test(app = create)]
async fn without_mail_everything_else_works(app: Application) -> laravel::Result<()> {
    let boss = admin().await?;
    app.get("/api/session").await.assert_json(json!({ "registration": "closed", "mail": false }));
    app.patch("/api/server")
        .acting_as(&boss)
        .json(json!({ "registration": "open" }))
        .await
        .assert_invalid(&["registration"]);
    let invite = json!({ "role": "editor", "email": "camille@example.com" });
    app.post("/api/teams/1/invitations").acting_as(&boss).json(invite).await.assert_conflict();
    Ok(())
}

#[laravel::test(app = create)]
async fn someone_deletes_their_account(app: Application) -> laravel::Result<()> {
    let boss = admin().await?;
    let someone = stranger().await?;
    let wrong = json!({ "current_password": "not this one" });
    let right = json!({ "current_password": "a long password" });
    app.delete("/api/account").acting_as(&someone).json(wrong).await.assert_unprocessable();
    app.delete("/api/account").acting_as(&someone).json(&right).await.assert_no_content();
    assert!(User::find(someone.id).await?.is_none());
    // The server would be left to nobody.
    app.delete("/api/account").acting_as(&boss).json(&right).await.assert_conflict();
    Ok(())
}

#[laravel::test(app = create_with_mail)]
async fn people_learn_that_an_administrator_changed_their_account(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();
    let (boss, someone) = (admin().await?, stranger().await?);
    let address = format!("/api/users/{}", someone.id);
    let change = async |body| {
        app.patch(&address).acting_as(&boss).json(body).await.assert_ok();
    };

    // What the interface sends when only the name changes.
    change(json!({ "name": "Zoé", "email": someone.email, "is_admin": false })).await;
    change(json!({ "password": "another long password" })).await;
    let text = sent(&mail, &someone.email, "modifié").await;
    assert!(text.contains(&format!("{}, qui administre le serveur, a changé le mot de passe de", boss.name)), "{text}");
    assert_eq!(mail.sent::<Message>().len(), 1);

    // The address it had is told, not the new one.
    change(json!({ "email": "new@example.com" })).await;
    for _ in 0..200 {
        if mail.sent::<Message>().len() == 2 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    let told = mail.sent::<Message>();
    assert_eq!(told.len(), 2);
    assert!(told.iter().all(|email| email.has_to(&someone.email)));
    assert!(told.iter().any(|email| email.text().is_some_and(|text| text.contains("a changé l'adresse e-mail de"))));
    Ok(())
}
