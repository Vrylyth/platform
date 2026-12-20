use std::{
    hash::{BuildHasher, RandomState},
    mem,
};
use tokio::runtime::Handle;
use tracing::warn;

use redis::{
    AsyncCommands, Client, ExistenceCheck, RedisResult, SetExpiry, SetOptions, Value,
    aio::ConnectionManager, cmd, pipe,
};

use crate::constants::{LOCK_SUFFIX, REFRESH_LOCK_TTL};

use super::{connect, millis};

pub(super) struct HeldLock {
    client: Client,
    key: String,
    token: String,
    released: bool,
}

impl HeldLock {
    pub(super) async fn try_acquire(
        client: &Client,
        redis: &ConnectionManager,
        key: &str,
    ) -> RedisResult<Option<Self>> {
        let token = token();
        let options = SetOptions::default()
            .conditional_set(ExistenceCheck::NX)
            .with_expiration(SetExpiry::PX(millis(REFRESH_LOCK_TTL)));
        let acquired: Option<String> = redis
            .clone()
            .set_options(lock_key(key), &token, options)
            .await?;
        Ok(acquired.map(|_| Self {
            client: client.clone(),
            key: key.to_owned(),
            token,
            released: false,
        }))
    }

    pub(super) async fn release(mut self) {
        release(&self.client, &self.key, &self.token).await;
        self.released = true;
    }
}

impl Drop for HeldLock {
    fn drop(&mut self) {
        if self.released {
            return;
        }
        let client = self.client.clone();
        let key = mem::take(&mut self.key);
        let token = mem::take(&mut self.token);
        if let Ok(runtime) = Handle::try_current() {
            runtime.spawn(async move { release(&client, &key, &token).await });
        }
    }
}

async fn release(client: &Client, key: &str, token: &str) {
    let lock = lock_key(key);
    let released: RedisResult<()> = async {
        let mut connection = connect(client).await?;
        cmd("WATCH").arg(&lock).exec_async(&mut connection).await?;
        let holder: Option<String> = connection.get(&lock).await?;
        if holder.as_deref() == Some(token) {
            pipe()
                .atomic()
                .del(&lock)
                .query_async::<Option<Value>>(&mut connection)
                .await?;
        }
        Ok(())
    }
    .await;
    if let Err(error) = released {
        warn!(%error, key, "releasing the cache lock failed, it expires on its own");
    }
}

fn lock_key(key: &str) -> String {
    format!("{key}{LOCK_SUFFIX}")
}

fn token() -> String {
    format!(
        "{:016x}{:016x}",
        RandomState::new().hash_one(0_u8),
        RandomState::new().hash_one(1_u8)
    )
}
