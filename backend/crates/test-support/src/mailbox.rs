use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use foundation_mail::{Email, MailError, Mailer};

/// Keeps the emails a test caused.
#[derive(Clone, Default)]
pub struct Mailbox {
    inner: Arc<Mutex<Inner>>,
}

#[derive(Default)]
struct Inner {
    emails: Vec<Email>,
    fail_next: bool,
}

#[async_trait]
impl Mailer for Mailbox {
    async fn send(&self, email: Email) -> Result<(), MailError> {
        let mut inner = self.inner.lock().unwrap();
        if std::mem::take(&mut inner.fail_next) {
            return Err(MailError::Build("asked to fail".into()));
        }
        inner.emails.push(email);
        Ok(())
    }
}

impl Mailbox {
    pub fn fail_next(&self) {
        self.inner.lock().unwrap().fail_next = true;
    }

    pub fn last_for(&self, address: &str) -> Email {
        let inner = self.inner.lock().unwrap();
        let email = inner.emails.iter().rev().find(|email| email.to == address);
        email.unwrap_or_else(|| panic!("no email to {address}")).clone()
    }

    /// The six digits in the last email.
    pub fn code_for(&self, address: &str) -> String {
        let subject = self.last_for(address).subject;
        subject
            .split_whitespace()
            .last()
            .expect("a code in the subject")
            .to_owned()
    }
}
