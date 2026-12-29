use std::sync::LazyLock;
use std::time::Duration;

use redis::Script;

use crate::{AppError, Redis};

/// Counts and sets the end of the window in one step, so a crash can't leave a counter that
/// never ends.
static HIT: LazyLock<Script> = LazyLock::new(|| {
    Script::new(
        r"
        local count = redis.call('INCR', KEYS[1])
        if count == 1 then redis.call('PEXPIRE', KEYS[1], ARGV[1]) end
        return { count, redis.call('PTTL', KEYS[1]) }
        ",
    )
});

/// Allows something a number of times per window.
#[derive(Clone)]
pub struct Limiter {
    redis: Redis,
}

impl Limiter {
    pub fn new(redis: Redis) -> Self {
        Self { redis }
    }

    /// Counts one use. `Limited` once there were more than `max` in the window, `TryAgain` when
    /// Redis is down; the caller decides whether that stops the request.
    pub async fn hit(&self, key: &str, max: u32, window: Duration) -> Result<(), AppError> {
        let key = self.redis.key(&format!("limit:{key}"));
        let window = window.as_millis() as u64;
        let (count, left): (u32, i64) = self
            .redis
            .run(async |redis| HIT.key(key).arg(window).invoke_async(redis).await)
            .await?;
        if count <= max {
            return Ok(());
        }
        Err(AppError::Limited {
            retry_after: Duration::from_millis(left.max(1) as u64),
        })
    }

    /// Starts counting from zero again.
    pub async fn forget(&self, key: &str) -> Result<(), AppError> {
        let key = self.redis.key(&format!("limit:{key}"));
        self.redis
            .run(async |redis| redis::cmd("DEL").arg(key).query_async(redis).await)
            .await
    }
}
