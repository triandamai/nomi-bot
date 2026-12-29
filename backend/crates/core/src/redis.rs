//! One shared Redis connection that reconnects by itself. Nothing lives only in Redis if losing
//! it would lose someone's data.

use std::time::Duration;

use redis::aio::{ConnectionManager, ConnectionManagerConfig};

use crate::AppError;

/// Long enough for a busy server, short enough that people aren't left waiting when it's down.
const PATIENCE: Duration = Duration::from_millis(500);

#[derive(Clone)]
pub struct Redis {
    connection: ConnectionManager,
    prefix: String,
}

impl Redis {
    /// Doesn't connect yet, so the server starts even when Redis is down. Every key gets `prefix`.
    pub fn new(url: &str, prefix: impl Into<String>) -> Result<Self, redis::RedisError> {
        let config = ConnectionManagerConfig::new()
            .set_connection_timeout(Some(PATIENCE))
            .set_response_timeout(Some(PATIENCE))
            .set_number_of_retries(1);
        let connection = redis::Client::open(url)?.get_connection_manager_lazy(config)?;
        Ok(Self {
            connection,
            prefix: prefix.into(),
        })
    }

    pub fn key(&self, name: &str) -> String {
        format!("{}:{name}", self.prefix)
    }

    /// Runs a command or script, giving up quickly when Redis doesn't answer.
    pub async fn run<T>(
        &self,
        work: impl AsyncFnOnce(&mut ConnectionManager) -> Result<T, redis::RedisError>,
    ) -> Result<T, AppError> {
        let mut connection = self.connection.clone();
        match tokio::time::timeout(PATIENCE * 2, work(&mut connection)).await {
            Ok(answer) => Ok(answer?),
            Err(_) => {
                tracing::warn!("Redis didn't answer in time");
                Err(AppError::TryAgain)
            }
        }
    }
}
