use chrono::Utc;
use std::collections::{BTreeMap, HashMap};

use platform_outbox::{OutboxEvent, constants::EVENT_TYPE};
use rskafka::{
    client::{
        Client,
        error::{Error, ProtocolError},
        partition::{Compression, PartitionClient, UnknownTopicHandling},
    },
    record::Record,
};

use crate::constants::{
    CREATE_TOPIC_TIMEOUT_MS, MAX_PRODUCE_BYTES, TOPIC_PARTITION, TOPIC_PARTITIONS,
};

pub struct KafkaPublisher {
    client: Client,
    replication_factor: i16,
    partitions: HashMap<String, PartitionClient>,
}

impl KafkaPublisher {
    pub fn fits(event: &OutboxEvent) -> bool {
        event.size() <= MAX_PRODUCE_BYTES
    }

    pub fn split<T>(events: Vec<(T, OutboxEvent)>) -> Vec<Vec<(T, OutboxEvent)>> {
        let mut requests: Vec<Vec<(T, OutboxEvent)>> = Vec::new();
        let mut size = 0;
        for (id, event) in events {
            let event_size = event.size();
            match requests.last_mut() {
                Some(request) if size + event_size <= MAX_PRODUCE_BYTES => {
                    request.push((id, event));
                    size += event_size;
                }
                _ => {
                    requests.push(vec![(id, event)]);
                    size = event_size;
                }
            }
        }
        requests
    }

    pub fn new(client: Client, replication_factor: i16) -> Self {
        Self {
            client,
            replication_factor,
            partitions: HashMap::new(),
        }
    }

    pub async fn publish(&mut self, topic: &str, events: Vec<OutboxEvent>) -> Result<(), Error> {
        let records = events
            .into_iter()
            .map(|event| Record {
                key: Some(event.key.into_bytes()),
                value: Some(event.payload),
                headers: BTreeMap::from([(EVENT_TYPE.to_owned(), event.event_type.into_bytes())]),
                timestamp: Utc::now(),
            })
            .collect();
        self.partition(topic)
            .await?
            .produce(records, Compression::NoCompression)
            .await?;
        Ok(())
    }

    async fn partition(&mut self, topic: &str) -> Result<&PartitionClient, Error> {
        if !self.partitions.contains_key(topic) {
            self.create_topic(topic).await?;
            let client = self
                .client
                .partition_client(topic, TOPIC_PARTITION, UnknownTopicHandling::Retry)
                .await?;
            self.partitions.insert(topic.to_owned(), client);
        }
        Ok(&self.partitions[topic])
    }

    async fn create_topic(&self, topic: &str) -> Result<(), Error> {
        let created = self
            .client
            .controller_client()?
            .create_topic(
                topic,
                TOPIC_PARTITIONS,
                self.replication_factor,
                CREATE_TOPIC_TIMEOUT_MS,
            )
            .await;
        match created {
            Err(Error::ServerError {
                protocol_error: ProtocolError::TopicAlreadyExists,
                ..
            }) => Ok(()),
            other => other,
        }
    }
}
