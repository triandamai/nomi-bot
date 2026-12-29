use std::time::Duration;

use foundation_core::{AppError, SignedIn};
use jsonwebtoken::{Algorithm, DecodingKey, EncodingKey, Header, Validation, decode, encode, get_current_timestamp};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use uuid::Uuid;

const ACCESS_LIFETIME: Duration = Duration::from_secs(15 * 60);
/// Keeps other kinds of token, such as the broker's, from being used here.
const AUDIENCE: &str = "api";

#[derive(Serialize, Deserialize)]
struct Claims {
    sub: Uuid,
    device: Uuid,
    aud: String,
    exp: u64,
}

#[derive(Clone)]
pub struct AccessTokens {
    sign: EncodingKey,
    verify: DecodingKey,
    rules: Validation,
}

impl AccessTokens {
    pub fn new(secret: &str) -> anyhow::Result<Self> {
        let mut rules = Validation::new(Algorithm::HS256);
        rules.set_audience(&[AUDIENCE]);
        rules.set_required_spec_claims(&["exp", "aud", "sub"]);
        rules.leeway = 0;
        Ok(Self {
            sign: EncodingKey::from_secret(secret.as_bytes())?,
            verify: DecodingKey::from_secret(secret.as_bytes())?,
            rules,
        })
    }

    /// The token, and when it ends in milliseconds.
    pub fn create(&self, person: SignedIn) -> Result<(String, i64), AppError> {
        let exp = get_current_timestamp() + ACCESS_LIFETIME.as_secs();
        let claims = Claims {
            sub: person.user_id,
            device: person.device_id,
            aud: AUDIENCE.into(),
            exp,
        };
        let token = encode(&Header::new(Algorithm::HS256), &claims, &self.sign)
            .map_err(|error| AppError::Internal(error.into()))?;
        Ok((token, exp as i64 * 1000))
    }

    /// Whether it was made here and hasn't ended. The device may have been signed out since.
    pub fn read(&self, token: &str) -> Option<SignedIn> {
        let claims = decode::<Claims>(token, &self.verify, &self.rules).ok()?.claims;
        Some(SignedIn {
            user_id: claims.sub,
            device_id: claims.device,
        })
    }
}

pub fn new_refresh_token() -> String {
    hex::encode(rand::random::<[u8; 32]>())
}

/// Plain SHA-256 is enough here: the token is 256 random bits, so it can't be guessed.
pub fn hash(token: &str) -> String {
    hex::encode(Sha256::digest(token))
}
