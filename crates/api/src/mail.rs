// SPDX-License-Identifier: AGPL-3.0-only
//! E-mails: how they leave, and what they say.

use crate::models::Role;
use laravel::config::Section;
use laravel::mail::{Address, Email, Message, SentMessage, Transport};
use lettre::message::{Mailbox, Message as SmtpMessage};
use lettre::transport::smtp::authentication::Credentials;
use lettre::{AsyncSmtpTransport, AsyncTransport, Tokio1Executor};

/// Without a server, nothing that needs an e-mail is offered.
#[derive(Clone, Section)]
pub struct Smtp {
    #[env("SMTP_HOST")]
    pub host: Option<String>,
    /// 587 with `starttls`, 465 with `tls` and 25 with `none`, unless it is given.
    #[env("SMTP_PORT")]
    pub port: Option<u16>,
    #[env("SMTP_USERNAME")]
    pub username: Option<String>,
    #[env("SMTP_PASSWORD")]
    pub password: Option<String>,
    /// `starttls`, `tls`, or `none` for a server of the same machine.
    #[env("SMTP_SECURITY", default = "starttls")]
    pub security: String,
}

impl Smtp {
    pub fn host(&self) -> Option<&str> {
        self.host.as_deref().map(str::trim).filter(|host| !host.is_empty())
    }
}

/// Whether this server sends e-mails.
pub fn enabled() -> bool {
    laravel::config().section::<Smtp>().host().is_some()
}

pub struct SmtpTransport(AsyncSmtpTransport<Tokio1Executor>);

impl SmtpTransport {
    pub fn new(config: &Smtp) -> laravel::Result<Self> {
        let host = config.host().ok_or_else(|| laravel::Error::msg("SMTP_HOST is missing"))?;
        let mut transport = match config.security.trim() {
            "starttls" => AsyncSmtpTransport::<Tokio1Executor>::starttls_relay(host)?,
            "tls" => AsyncSmtpTransport::<Tokio1Executor>::relay(host)?,
            "none" => AsyncSmtpTransport::<Tokio1Executor>::builder_dangerous(host),
            other => {
                let message = format!("SMTP_SECURITY is `{other}`: expected starttls, tls or none");
                return Err(laravel::Error::msg(message));
            }
        };
        if let Some(port) = config.port {
            transport = transport.port(port);
        }
        if let (Some(username), Some(password)) = (&config.username, &config.password)
            && !username.is_empty()
        {
            transport = transport.credentials(Credentials::new(username.clone(), password.clone()));
        }
        Ok(Self(transport.build()))
    }
}

impl Transport for SmtpTransport {
    async fn send(&self, email: &Email) -> laravel::Result<SentMessage> {
        let mut message = SmtpMessage::builder().message_id(None).from(mailbox(email.from())?);
        message = message.subject(email.subject());
        for to in email.to() {
            message = message.to(mailbox(to)?);
        }
        let message = message.body(email.text().unwrap_or_default().to_owned())?;
        let id = message.headers().get_raw("Message-ID").unwrap_or_default().to_owned();
        self.0.send(message).await?;
        Ok(SentMessage::new(id))
    }
}

fn mailbox(address: &Address) -> laravel::Result<Mailbox> {
    Ok(Mailbox::new(address.name().map(str::to_owned), address.email().parse()?))
}

/// Send it while the answer goes back: how long it takes would tell whether an address has an account.
pub fn send_later(to: String, message: Message) {
    laravel::task::spawn(async move {
        if let Err(error) = laravel::mail::to(to).send(message).await {
            tracing::warn!(%error, "e-mail not sent");
        }
    });
}

/// A page of the interface. What comes after the `#` never reaches a server, nor its log.
pub fn link(page: &str, token: &str) -> String {
    format!("{}{page}#{token}", home())
}

pub fn home() -> String {
    let url = laravel::config().app.url.to_string();
    format!("{}/", url.trim_end_matches('/'))
}

pub fn confirm_address(link: &str) -> Message {
    write(
        "Crée ton compte Fadrcast",
        &format!(
            "Pour confirmer ton adresse et créer ton compte, ouvre ce lien :\n\n{link}\n\n\
             Il est valable une heure et ne sert qu'une fois.\n\n\
             Si tu n'as rien demandé, ignore ce message : aucun compte ne sera créé."
        ),
    )
}

pub fn already_registered(login: &str) -> Message {
    write(
        "Tu as déjà un compte Fadrcast",
        &format!(
            "Quelqu'un, sans doute toi, a voulu créer un compte avec cette adresse, qui en a déjà un.\n\n\
             Pour te connecter ou choisir un nouveau mot de passe :\n\n{login}\n\n\
             Si ce n'était pas toi, tu n'as rien à faire."
        ),
    )
}

pub fn new_password(link: &str) -> Message {
    write(
        "Ton nouveau mot de passe Fadrcast",
        &format!(
            "Pour choisir un nouveau mot de passe, ouvre ce lien :\n\n{link}\n\n\
             Il est valable une heure et ne sert qu'une fois.\n\n\
             Si tu n'as rien demandé, ignore ce message : ton mot de passe ne change pas."
        ),
    )
}

/// `by` is the administrator of the server who did it.
pub fn account_changed(by: &str, password: bool, email: bool) -> Message {
    let what = match (password, email) {
        (true, true) => "le mot de passe et l'adresse e-mail",
        (false, true) => "l'adresse e-mail",
        _ => "le mot de passe",
    };
    write(
        "Ton compte Fadrcast a été modifié",
        &format!(
            "{by}, qui administre le serveur, a changé {what} de ton compte.\n\n\
             Si tu ne t'y attendais pas, demande-lui pourquoi."
        ),
    )
}

pub fn invitation(from: &str, team: &str, role: Role, link: &str) -> Message {
    let role = match role {
        Role::Owner => "propriétaire",
        Role::Admin => "administrateur",
        Role::Editor => "programmateur",
    };
    write(
        &format!("Invitation dans l'équipe {team}"),
        &format!(
            "{from} t'invite dans l'équipe « {team} » sur Fadrcast, avec le rôle {role}.\n\n\
             Pour accepter, ouvre ce lien :\n\n{link}\n\n\
             Il est valable 7 jours et ne sert qu'une fois."
        ),
    )
}

pub fn about_versions(subject: &str, text: &str) -> Message {
    write(subject, text)
}

fn write(subject: &str, text: &str) -> Message {
    // Names are typed by people: one line only.
    let subject: String = subject.chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
    Message::new().subject(subject).text(format!("Bonjour,\n\n{text}\n"))
}
