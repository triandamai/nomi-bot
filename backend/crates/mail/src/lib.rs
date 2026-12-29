//! Sending email through any SMTP provider.

use std::time::Duration;

use async_trait::async_trait;
use foundation_core::config::{Smtp, SmtpSecurity};
use lettre::message::Mailbox;
use lettre::message::header::ContentType;
use lettre::transport::smtp::authentication::Credentials;
use lettre::{Address, AsyncSmtpTransport, AsyncTransport, Message, Tokio1Executor};

#[derive(Clone, Debug)]
pub struct Email {
    pub to: String,
    pub subject: String,
    pub text: String,
}

#[derive(Debug, thiserror::Error)]
pub enum MailError {
    #[error("the email couldn't be put together: {0}")]
    Build(String),
    /// Only the code, because mail servers like to repeat the address in their answer.
    #[error("the mail server refused or didn't answer: {}", .0.status().map_or("no answer".into(), |code| code.to_string()))]
    Send(#[from] lettre::transport::smtp::Error),
}

#[async_trait]
pub trait Mailer: Send + Sync {
    async fn send(&self, email: Email) -> Result<(), MailError>;
}

/// The address as it is stored, or `None` when mail can't be sent to it.
pub fn clean_address(input: &str) -> Option<String> {
    let address = input.trim().to_lowercase();
    let has_domain = address.rsplit_once('@').is_some_and(|(_, domain)| domain.contains('.'));
    (address.len() <= 254 && has_domain && address.parse::<Address>().is_ok()).then_some(address)
}

pub struct SmtpMailer {
    transport: AsyncSmtpTransport<Tokio1Executor>,
    from: Mailbox,
}

impl SmtpMailer {
    pub fn new(config: &Smtp) -> Result<Self, MailError> {
        let from = config
            .from
            .parse()
            .map_err(|_| MailError::Build("MAIL_FROM isn't an address".into()))?;
        type Transport = AsyncSmtpTransport<Tokio1Executor>;
        let mut transport = match config.security {
            SmtpSecurity::StartTls => Transport::starttls_relay(&config.host)?,
            SmtpSecurity::Tls => Transport::relay(&config.host)?,
            SmtpSecurity::None => Transport::builder_dangerous(&config.host),
        }
        .port(config.port)
        .timeout(Some(Duration::from_secs(15)));
        if let (Some(username), Some(password)) = (&config.username, &config.password) {
            transport = transport.credentials(Credentials::new(username.clone(), password.clone()));
        }
        Ok(Self {
            transport: transport.build(),
            from,
        })
    }
}

#[async_trait]
impl Mailer for SmtpMailer {
    async fn send(&self, email: Email) -> Result<(), MailError> {
        let to = email
            .to
            .parse()
            .map_err(|_| MailError::Build("the receiver isn't an address".into()))?;
        let message = Message::builder()
            .from(self.from.clone())
            .to(to)
            .subject(email.subject)
            .header(ContentType::TEXT_PLAIN)
            .body(email.text)
            .map_err(|error| MailError::Build(error.to_string()))?;
        self.transport.send(message).await?;
        Ok(())
    }
}

/// Prints emails instead of sending them. Development only: production refuses to start without
/// SMTP settings.
pub struct ConsoleMailer;

#[async_trait]
impl Mailer for ConsoleMailer {
    async fn send(&self, email: Email) -> Result<(), MailError> {
        println!(
            "\n--- Email to {}\n{}\n\n{}\n---\n",
            email.to, email.subject, email.text
        );
        Ok(())
    }
}
