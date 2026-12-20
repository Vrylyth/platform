use std::time::Instant;
use tracing::warn;

use platform_outbox::{
    OutboxEvent,
    constants::{DEAD_LETTER_STREAM, STREAM},
};
use redis::{
    AsyncCommands, Client, RedisResult,
    aio::{ConnectionManager, ConnectionManagerConfig},
    pipe,
    streams::{
        StreamAutoClaimOptions, StreamAutoClaimReply, StreamId, StreamMaxlen, StreamReadOptions,
        StreamReadReply,
    },
};

use crate::constants::{
    BATCH_SIZE, BLOCK, CLAIM_INTERVAL, CLAIM_MIN_IDLE, CLAIM_SCAN_DONE, DEAD_LETTER_MAXLEN,
    FROM_STREAM_START, GROUP, GROUP_EXISTS, RESPONSE_TIMEOUT,
};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Cursor {
    OwnPending,
    NewEntries,
}

impl Cursor {
    fn id(self) -> &'static str {
        match self {
            Self::OwnPending => "0",
            Self::NewEntries => ">",
        }
    }
}

pub struct OutboxReader {
    redis: ConnectionManager,
    consumer: String,
    claim_from: String,
    next_claim: Instant,
}

impl OutboxReader {
    pub async fn connect(redis: &Client, consumer: String) -> RedisResult<Self> {
        let config = ConnectionManagerConfig::new().set_response_timeout(Some(RESPONSE_TIMEOUT));
        Ok(Self {
            redis: redis.get_connection_manager_with_config(config).await?,
            consumer,
            claim_from: CLAIM_SCAN_DONE.to_owned(),
            next_claim: Instant::now(),
        })
    }

    pub async fn ensure_group(&mut self) -> RedisResult<()> {
        let created: RedisResult<()> = self
            .redis
            .xgroup_create_mkstream(STREAM, GROUP, FROM_STREAM_START)
            .await;
        match created {
            Err(error) if error.code() == Some(GROUP_EXISTS) => Ok(()),
            other => other,
        }
    }

    pub async fn read(&mut self, cursor: Cursor) -> RedisResult<Vec<StreamId>> {
        if Instant::now() >= self.next_claim {
            match self.claim_abandoned().await {
                Ok(claimed) if !claimed.is_empty() => return Ok(claimed),
                Ok(_) => {}
                Err(error) => {
                    warn!(%error, "claiming abandoned entries failed, retrying later");
                    self.next_claim = Instant::now() + CLAIM_INTERVAL;
                }
            }
        }
        let options = StreamReadOptions::default()
            .group(GROUP, &self.consumer)
            .count(BATCH_SIZE)
            .block(usize::try_from(BLOCK.as_millis()).unwrap_or(usize::MAX));
        let reply: Option<StreamReadReply> = self
            .redis
            .xread_options(&[STREAM], &[cursor.id()], &options)
            .await?;
        Ok(reply
            .into_iter()
            .flat_map(|reply| reply.keys)
            .flat_map(|key| key.ids)
            .collect())
    }

    async fn claim_abandoned(&mut self) -> RedisResult<Vec<StreamId>> {
        let reply: StreamAutoClaimReply = self
            .redis
            .xautoclaim_options(
                STREAM,
                GROUP,
                &self.consumer,
                u64::try_from(CLAIM_MIN_IDLE.as_millis()).unwrap_or(u64::MAX),
                &self.claim_from,
                StreamAutoClaimOptions::default().count(BATCH_SIZE),
            )
            .await?;
        let scan_done = reply.next_stream_id == CLAIM_SCAN_DONE;
        self.next_claim = if scan_done && reply.claimed.is_empty() {
            Instant::now() + CLAIM_INTERVAL
        } else {
            Instant::now()
        };
        self.claim_from = reply.next_stream_id;
        Ok(reply.claimed)
    }

    pub async fn complete(&mut self, ids: &[&str], dead: &[OutboxEvent]) -> RedisResult<()> {
        let mut pipeline = pipe();
        pipeline.atomic();
        for event in dead {
            pipeline.xadd_maxlen(
                DEAD_LETTER_STREAM,
                StreamMaxlen::Approx(DEAD_LETTER_MAXLEN),
                "*",
                &event.fields(),
            );
        }
        pipeline
            .xack(STREAM, GROUP, ids)
            .xdel(STREAM, ids)
            .exec_async(&mut self.redis)
            .await
    }
}
