//! Six-digit codes sent by email. They live in Redis only, as a hash, for ten minutes.

use std::sync::LazyLock;
use std::time::Duration;

use foundation_core::{AppError, Limiter, Redis};
use redis::Script;
use sha2::{Digest, Sha256};

pub const LIFETIME: Duration = Duration::from_secs(10 * 60);
pub const WAIT: Duration = Duration::from_secs(60);
const PER_HOUR: u32 = 10;
const TRIES: u32 = 5;

/// 0: no code, or that was the last try. 1: wrong. 2: right. Counting and comparing in one step
/// means many guesses at once don't get more tries.
static CHECK: LazyLock<Script> = LazyLock::new(|| {
    Script::new(
        r"
        local right = redis.call('HGET', KEYS[1], 'hash')
        if not right then return 0 end
        if right == ARGV[1] then return 2 end
        if redis.call('HINCRBY', KEYS[1], 'tries', 1) >= tonumber(ARGV[2]) then
            redis.call('DEL', KEYS[1])
            return 0
        end
        return 1
        ",
    )
});

static SAVE: LazyLock<Script> = LazyLock::new(|| {
    Script::new(
        r"
        redis.call('DEL', KEYS[1])
        redis.call('HSET', KEYS[1], 'hash', ARGV[1])
        redis.call('PEXPIRE', KEYS[1], ARGV[2])
        ",
    )
});

/// Only one of several right answers gets to use the code.
static USE: LazyLock<Script> = LazyLock::new(|| {
    Script::new("if redis.call('HGET', KEYS[1], 'hash') == ARGV[1] then return redis.call('DEL', KEYS[1]) end return 0")
});

#[derive(Clone)]
pub struct Codes {
    redis: Redis,
    limiter: Limiter,
    secret: String,
}

/// Addresses aren't written into Redis keys as they are.
fn fingerprint(email: &str) -> String {
    hex::encode(Sha256::digest(email))
}

/// The limit of one code per minute. Public for the test support only.
pub fn minute_limit(email: &str) -> String {
    format!("code-minute:{}", fingerprint(email))
}

/// A code that was right and is still to be used up.
pub struct RightCode {
    key: String,
    hash: String,
}

impl Codes {
    pub fn new(redis: Redis, limiter: Limiter, secret: String) -> Self {
        Self { redis, limiter, secret }
    }

    fn key(&self, email: &str) -> String {
        self.redis.key(&format!("code:{}", fingerprint(email)))
    }

    /// With the server's secret, or a leaked Redis could be searched for the million codes.
    fn hash(&self, email: &str, code: &str) -> String {
        let digits: String = code.chars().filter(char::is_ascii_digit).collect();
        hex::encode(Sha256::digest(format!(
            "emailed-code\0{}\0{email}\0{digits}",
            self.secret
        )))
    }

    /// Makes a new code. The one before it stops working.
    pub async fn create(&self, email: &str) -> Result<String, AppError> {
        self.limiter.hit(&minute_limit(email), 1, WAIT).await?;
        let hour = Duration::from_secs(60 * 60);
        self.limiter
            .hit(&format!("code-hour:{}", fingerprint(email)), PER_HOUR, hour)
            .await?;
        let code = format!("{:06}", rand::random_range(0..1_000_000));
        let (key, hash) = (self.key(email), self.hash(email, &code));
        let lifetime = LIFETIME.as_millis() as u64;
        self.redis
            .run(async |redis| SAVE.key(key).arg(hash).arg(lifetime).invoke_async::<()>(redis).await)
            .await?;
        Ok(code)
    }

    /// The email never left, so another code may be asked for at once.
    pub async fn not_sent(&self, email: &str) {
        let _ = self.limiter.forget(&minute_limit(email)).await;
    }

    pub async fn check(&self, email: &str, code: &str) -> Result<RightCode, AppError> {
        let right = RightCode {
            key: self.key(email),
            hash: self.hash(email, code),
        };
        let result: u8 = self
            .redis
            .run(async |redis| {
                CHECK
                    .key(&right.key)
                    .arg(&right.hash)
                    .arg(TRIES)
                    .invoke_async(redis)
                    .await
            })
            .await?;
        match result {
            2 => Ok(right),
            1 => Err(AppError::invalid("wrong_code", "code")),
            _ => Err(AppError::Conflict("code_expired")),
        }
    }

    /// Call it last, just before saving what the code allows.
    pub async fn use_up(&self, code: RightCode) -> Result<(), AppError> {
        let used: u8 = self
            .redis
            .run(async |redis| USE.key(&code.key).arg(&code.hash).invoke_async(redis).await)
            .await?;
        if used == 1 {
            Ok(())
        } else {
            Err(AppError::Conflict("code_expired"))
        }
    }
}
