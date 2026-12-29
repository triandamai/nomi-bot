use std::time::Duration;

use foundation_core::AppError;
use jsonwebtoken::{EncodingKey, Header, encode, get_current_timestamp};
use serde::Serialize;

pub const TOKEN_LIFETIME: Duration = Duration::from_secs(15 * 60);
/// Checked by the broker, so a token for the API can't be used there, nor the other way round.
const AUDIENCE: &str = "broker";

#[derive(Serialize)]
struct Claims<'a> {
    aud: &'static str,
    exp: u64,
    clientid: &'a str,
    superuser: bool,
    acl: Vec<Rule<'a>>,
}

#[derive(Serialize)]
struct Rule<'a> {
    permission: &'static str,
    action: &'static str,
    topic: &'a str,
}

/// Makes the tokens the broker accepts. They only ever allow listening.
#[derive(Clone)]
pub struct BrokerTokens {
    key: EncodingKey,
}

impl BrokerTokens {
    pub fn new(secret: &str) -> anyhow::Result<Self> {
        Ok(Self {
            key: EncodingKey::from_secret(secret.as_bytes())?,
        })
    }

    /// Lets one device listen to these topics and nothing else. Also gives its end, in milliseconds.
    pub fn listen(&self, client_id: &str, topics: &[String], lifetime: Duration) -> Result<(String, i64), AppError> {
        let exp = get_current_timestamp() + lifetime.as_secs();
        let rule = |topic| Rule {
            permission: "allow",
            action: "subscribe",
            topic,
        };
        let acl = topics.iter().map(|topic| rule(topic.as_str())).collect();
        let claims = Claims {
            aud: AUDIENCE,
            exp,
            clientid: client_id,
            superuser: false,
            acl,
        };
        let token = encode(&Header::default(), &claims, &self.key).map_err(|error| AppError::Internal(error.into()))?;
        Ok((token, exp as i64 * 1000))
    }
}
