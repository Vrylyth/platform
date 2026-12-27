use std::fmt::Write;

use redis::{Client, RedisResult, aio::ConnectionManager, cmd, pipe};

use crate::{Error, constants::ATTEMPT_WINDOW};

#[derive(Clone)]
pub struct Attempts {
    redis: ConnectionManager,
    service: &'static str,
}

impl Attempts {
    pub async fn connect(redis: &Client, service: &'static str) -> RedisResult<Self> {
        let redis = redis.get_connection_manager().await?;
        Ok(Self { redis, service })
    }

    pub async fn count(&self, action: &str, subject: &[u8], limit: u32) -> Result<(), Error> {
        let key = self.key(action, subject);
        let (attempts,): (u32,) = pipe()
            .atomic()
            .incr(&key, 1)
            .cmd("EXPIRE")
            .arg(&key)
            .arg(ATTEMPT_WINDOW.as_secs())
            .arg("NX")
            .ignore()
            .query_async(&mut self.redis.clone())
            .await
            .map_err(|error| Error::unavailable("Redis", &error))?;
        if attempts > limit {
            return Err(Error::TooManyRequests);
        }
        Ok(())
    }

    pub async fn reset(&self, action: &str, subject: &[u8]) -> Result<(), Error> {
        cmd("DEL")
            .arg(self.key(action, subject))
            .exec_async(&mut self.redis.clone())
            .await
            .map_err(|error| Error::unavailable("Redis", &error))
    }

    fn key(&self, action: &str, subject: &[u8]) -> String {
        let mut key = format!("{}:attempts:{action}:", self.service);
        for byte in subject {
            let _infallible = write!(key, "{byte:02x}");
        }
        key
    }
}
