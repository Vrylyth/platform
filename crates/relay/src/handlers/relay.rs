use rskafka::client::{Client as KafkaClient, error::Error as KafkaError};
use std::collections::BTreeMap;
use thiserror::Error;
use tokio::time::sleep;
use tracing::{error, warn};

use platform_outbox::OutboxEvent;
use redis::{Client, RedisError, RedisResult, streams::StreamId};

use crate::clients::{
    kafka::KafkaPublisher,
    outbox_reader::{Cursor, OutboxReader},
};

use crate::constants::RETRY_DELAY;

pub struct Relay {
    outbox: OutboxReader,
    kafka: KafkaPublisher,
}

#[derive(Debug, Error)]
enum RelayError {
    #[error(transparent)]
    Kafka(#[from] KafkaError),
    #[error(transparent)]
    Redis(#[from] RedisError),
}

impl Relay {
    pub async fn connect(
        redis: &Client,
        kafka: KafkaClient,
        consumer: String,
        replication_factor: i16,
    ) -> RedisResult<Self> {
        Ok(Self {
            outbox: OutboxReader::connect(redis, consumer).await?,
            kafka: KafkaPublisher::new(kafka, replication_factor),
        })
    }

    pub async fn run(mut self) -> RedisResult<()> {
        self.outbox.ensure_group().await?;
        let mut cursor = Cursor::OwnPending;
        loop {
            let entries = match self.outbox.read(cursor).await {
                Ok(entries) => entries,
                Err(error) => {
                    warn!(%error, "reading the outbox failed, retrying");
                    sleep(RETRY_DELAY).await;
                    continue;
                }
            };
            if entries.is_empty() {
                cursor = Cursor::NewEntries;
                continue;
            }
            if let Err(error) = self.relay_batch(&entries).await {
                warn!(%error, "publishing to Kafka failed, retrying pending entries");
                sleep(RETRY_DELAY).await;
                cursor = Cursor::OwnPending;
            }
        }
    }

    async fn relay_batch(&mut self, entries: &[StreamId]) -> Result<(), RelayError> {
        let mut topics: BTreeMap<String, Vec<(&str, OutboxEvent)>> = BTreeMap::new();
        let mut settled = Vec::new();
        let mut dead = Vec::new();
        for entry in entries {
            match OutboxEvent::from_entry(entry) {
                Some(event) if KafkaPublisher::fits(&event) => {
                    topics
                        .entry(event.topic.clone())
                        .or_default()
                        .push((entry.id.as_str(), event));
                }
                Some(event) => {
                    error!(
                        id = entry.id,
                        topic = event.topic,
                        "moving an oversized event to the dead-letter stream"
                    );
                    settled.push(entry.id.as_str());
                    dead.push(event);
                }
                None => {
                    error!(id = entry.id, "dropping malformed outbox entry");
                    settled.push(entry.id.as_str());
                }
            }
        }
        if !settled.is_empty() {
            self.outbox.complete(&settled, &dead).await?;
        }
        for (topic, events) in topics {
            for request in KafkaPublisher::split(events) {
                let (ids, events): (Vec<&str>, Vec<OutboxEvent>) = request.into_iter().unzip();
                self.kafka.publish(&topic, events).await?;
                self.outbox.complete(&ids, &[]).await?;
            }
        }
        Ok(())
    }
}
