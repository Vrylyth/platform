mod cache;
pub mod constants;

pub use cache::{RefreshFailed, SealedCache};

use prost::Name;
use std::collections::HashMap;

use platform_security::PayloadCipher;
use redis::{Pipeline, Value, from_redis_value_ref, streams::StreamId};

use crate::constants::{EVENT_TYPE, KEY, PAYLOAD, STREAM, TOPIC};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OutboxEvent {
    pub topic: String,
    pub key: String,
    pub event_type: String,
    pub payload: Vec<u8>,
}

impl OutboxEvent {
    pub fn seal<M: Name>(cipher: &PayloadCipher, topic: &str, key: &str, event: &M) -> Self {
        Self {
            topic: topic.to_owned(),
            key: key.to_owned(),
            event_type: M::full_name(),
            payload: cipher.seal(topic.as_bytes(), &event.encode_to_vec()),
        }
    }

    pub fn fields(&self) -> [(&'static str, &[u8]); 4] {
        [
            (TOPIC, self.topic.as_bytes()),
            (KEY, self.key.as_bytes()),
            (EVENT_TYPE, self.event_type.as_bytes()),
            (PAYLOAD, self.payload.as_slice()),
        ]
    }

    pub fn size(&self) -> usize {
        self.fields()
            .iter()
            .map(|(name, value)| name.len() + value.len())
            .sum()
    }

    pub fn append_to(&self, pipeline: &mut Pipeline) {
        pipeline.xadd(STREAM, "*", &self.fields());
    }

    pub fn from_entry(entry: &StreamId) -> Option<Self> {
        let fields = &entry.map;
        Some(Self {
            topic: text(fields, TOPIC)?,
            key: text(fields, KEY)?,
            event_type: text(fields, EVENT_TYPE)?,
            payload: bytes(fields, PAYLOAD)?,
        })
    }
}

fn bytes(fields: &HashMap<String, Value>, name: &str) -> Option<Vec<u8>> {
    from_redis_value_ref(fields.get(name)?).ok()
}

fn text(fields: &HashMap<String, Value>, name: &str) -> Option<String> {
    String::from_utf8(bytes(fields, name)?).ok()
}
