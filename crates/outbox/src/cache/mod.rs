mod lock;

use platform_config::Error;
use std::{future::Future, time::Duration};
use tokio::time::{sleep, timeout};
use tracing::{info, warn};

use platform_security::PayloadCipher;
use prost::Message;
use redis::{
    AsyncCommands, AsyncConnectionConfig, Client, RedisResult, Value,
    aio::{ConnectionManager, ConnectionManagerConfig, MultiplexedConnection},
    cmd, pipe,
};

use crate::OutboxEvent;
use lock::HeldLock;

use crate::constants::{
    REDIS_TIMEOUT, REFRESH_FAILED_SUFFIX, REFRESH_FAILED_TTL, REFRESH_LOCK_TTL, REFRESH_POLL,
    VERSION_SUFFIX,
};

pub struct SealedCache {
    client: Client,
    redis: ConnectionManager,
    cipher: PayloadCipher,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RefreshFailed;

enum Miss<M> {
    Hit(M),
    Owner(Box<HeldLock>),
    Failed,
    Uncached,
}

impl SealedCache {
    pub async fn connect(client: &Client, cipher: PayloadCipher) -> RedisResult<Self> {
        let config = ConnectionManagerConfig::new()
            .set_connection_timeout(Some(REDIS_TIMEOUT))
            .set_response_timeout(Some(REDIS_TIMEOUT));
        Ok(Self {
            client: client.clone(),
            redis: client.get_connection_manager_with_config(config).await?,
            cipher,
        })
    }

    pub async fn get<M: Message + Default>(&self, key: &str) -> Option<M> {
        let sealed: Option<Vec<u8>> = self
            .redis
            .clone()
            .get(key)
            .await
            .inspect_err(|error| warn!(%error, key, "cache read failed"))
            .ok()?;
        self.open(key, &sealed?)
    }

    pub async fn get_or_refresh<M, E, F, Fut>(
        &self,
        key: &str,
        ttl: Duration,
        refresh: F,
    ) -> Result<M, E>
    where
        M: Message + Default,
        E: From<RefreshFailed>,
        F: FnOnce() -> Fut,
        Fut: Future<Output = Result<(M, OutboxEvent), E>>,
    {
        match self.wait_for_entry_or_lock(key).await {
            Miss::Hit(value) => Ok(value),
            Miss::Failed => Err(RefreshFailed.into()),
            Miss::Uncached => self.refresh_without_cache(key, refresh).await,
            Miss::Owner(lock) => self.refresh_as_owner(key, ttl, *lock, refresh).await,
        }
    }

    pub async fn delete_with_event(&self, key: &str, event: &OutboxEvent) -> RedisResult<()> {
        let mut pipeline = pipe();
        pipeline.atomic().del(key).incr(version_key(key), 1);
        event.append_to(&mut pipeline);
        pipeline.exec_async(&mut self.redis.clone()).await
    }

    async fn wait_for_entry_or_lock<M: Message + Default>(&self, key: &str) -> Miss<M> {
        loop {
            let polled: RedisResult<(Option<Vec<u8>>, bool)> = pipe()
                .get(key)
                .exists(failed_key(key))
                .query_async(&mut self.redis.clone())
                .await;
            match polled {
                Ok((Some(sealed), _)) => {
                    if let Some(value) = self.open(key, &sealed) {
                        return Miss::Hit(value);
                    }
                    if self.redis.clone().del::<_, ()>(key).await.is_err() {
                        return Miss::Uncached;
                    }
                    continue;
                }
                Ok((None, true)) => return Miss::Failed,
                Ok((None, false)) => {}
                Err(error) => {
                    warn!(%error, key, "cache read failed, refreshing without the cache");
                    return Miss::Uncached;
                }
            }
            match HeldLock::try_acquire(&self.client, &self.redis, key).await {
                Ok(Some(lock)) => return Miss::Owner(Box::new(lock)),
                Ok(None) => sleep(REFRESH_POLL).await,
                Err(error) => {
                    warn!(%error, key, "cache lock failed, refreshing without the cache");
                    return Miss::Uncached;
                }
            }
        }
    }

    async fn refresh_as_owner<M, E, F, Fut>(
        &self,
        key: &str,
        ttl: Duration,
        lock: HeldLock,
        refresh: F,
    ) -> Result<M, E>
    where
        M: Message + Default,
        E: From<RefreshFailed>,
        F: FnOnce() -> Fut,
        Fut: Future<Output = Result<(M, OutboxEvent), E>>,
    {
        let deadline = REFRESH_LOCK_TTL.saturating_sub(REDIS_TIMEOUT);
        let refreshed = timeout(deadline, self.refresh_holding_lock(key, ttl, refresh))
            .await
            .unwrap_or_else(|_| {
                warn!(key, "refresh outran its lock, giving up");
                Err(RefreshFailed.into())
            });
        if refreshed.is_err() {
            self.mark_failed(key).await;
        }
        lock.release().await;
        refreshed
    }

    async fn refresh_holding_lock<M, E, F, Fut>(
        &self,
        key: &str,
        ttl: Duration,
        refresh: F,
    ) -> Result<M, E>
    where
        M: Message + Default,
        F: FnOnce() -> Fut,
        Fut: Future<Output = Result<(M, OutboxEvent), E>>,
    {
        let Ok(mut connection) = self.watch_version(key).await.inspect_err(|error| {
            warn!(%error, key, "cannot watch the cache version, refreshing without the cache");
        }) else {
            return self.refresh_without_cache(key, refresh).await;
        };
        let cached: Option<Vec<u8>> = connection.get(key).await.unwrap_or(None);
        if let Some(value) = cached.and_then(|sealed| self.open(key, &sealed)) {
            return Ok(value);
        }
        let (value, event) = refresh().await?;
        self.store_unless_deleted(&mut connection, key, &value, ttl, &event)
            .await;
        Ok(value)
    }

    async fn refresh_without_cache<M, E, F, Fut>(&self, key: &str, refresh: F) -> Result<M, E>
    where
        F: FnOnce() -> Fut,
        Fut: Future<Output = Result<(M, OutboxEvent), E>>,
    {
        let (value, event) = refresh().await?;
        let mut pipeline = pipe();
        event.append_to(&mut pipeline);
        if let Err(error) = pipeline.exec_async(&mut self.redis.clone()).await {
            warn!(%error, key, "recording the refresh event failed");
        }
        Ok(value)
    }

    async fn watch_version(&self, key: &str) -> RedisResult<MultiplexedConnection> {
        let mut connection = connect(&self.client).await?;
        cmd("WATCH")
            .arg(version_key(key))
            .exec_async(&mut connection)
            .await?;
        Ok(connection)
    }

    async fn store_unless_deleted(
        &self,
        connection: &mut MultiplexedConnection,
        key: &str,
        value: &impl Message,
        ttl: Duration,
        event: &OutboxEvent,
    ) {
        let mut pipeline = pipe();
        pipeline.atomic().set_ex(
            key,
            self.cipher.seal(key.as_bytes(), &value.encode_to_vec()),
            ttl.as_secs(),
        );
        event.append_to(&mut pipeline);
        match pipeline.query_async::<Option<Value>>(connection).await {
            Ok(Some(_)) => {}
            Ok(None) => info!(key, "skipped caching a refresh that a delete overtook"),
            Err(error) => warn!(%error, key, "caching the refresh failed"),
        }
    }

    async fn mark_failed(&self, key: &str) {
        let marked: RedisResult<()> = self
            .redis
            .clone()
            .pset_ex(failed_key(key), 1, millis(REFRESH_FAILED_TTL))
            .await;
        if let Err(error) = marked {
            warn!(%error, key, "cannot mark the refresh as failed, waiters will retry it");
        }
    }

    fn open<M: Message + Default>(&self, key: &str, sealed: &[u8]) -> Option<M> {
        let plaintext = self
            .cipher
            .unseal(key.as_bytes(), sealed)
            .inspect_err(|error| warn!(%error, key, "discarding unreadable cache entry"))
            .ok()?;
        M::decode(plaintext.as_slice())
            .inspect_err(|error| warn!(%error, key, "discarding undecodable cache entry"))
            .ok()
    }
}

impl From<RefreshFailed> for Error {
    fn from(_: RefreshFailed) -> Self {
        Self::Unavailable("upstream")
    }
}

async fn connect(client: &Client) -> RedisResult<MultiplexedConnection> {
    let config = AsyncConnectionConfig::new()
        .set_connection_timeout(Some(REDIS_TIMEOUT))
        .set_response_timeout(Some(REDIS_TIMEOUT));
    client
        .get_multiplexed_async_connection_with_config(&config)
        .await
}

fn millis(duration: Duration) -> u64 {
    u64::try_from(duration.as_millis()).unwrap_or(u64::MAX)
}

fn version_key(key: &str) -> String {
    format!("{key}{VERSION_SUFFIX}")
}

fn failed_key(key: &str) -> String {
    format!("{key}{REFRESH_FAILED_SUFFIX}")
}
