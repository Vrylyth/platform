use std::time::Duration;
use tokio::time::{sleep, timeout};

use platform_outbox::{
    OutboxEvent,
    constants::{DEAD_LETTER_STREAM, EVENT_TYPE, STREAM},
};
use platform_relay::constants::MAX_PRODUCE_BYTES;
use platform_tests::support::RelayStack;
use redis::{AsyncCommands, aio::ConnectionManager, pipe};

const TOPIC: &str = "relay.test.v1";
const DELIVERY_LIMIT: Duration = Duration::from_secs(30);

#[tokio::test]
async fn delivers_outbox_events_to_kafka_in_order_and_empties_the_outbox() {
    let mut stack = RelayStack::start().await;
    let events = [event("first", b"one"), event("second", b"two")];

    append(&mut stack.redis, &events).await;
    let records = timeout(DELIVERY_LIMIT, stack.published(TOPIC, events.len()))
        .await
        .unwrap();

    assert_eq!(records.len(), events.len());
    for (record, event) in records.iter().zip(&events) {
        assert_eq!(record.key.as_deref(), Some(event.key.as_bytes()));
        assert_eq!(record.value.as_deref(), Some(event.payload.as_slice()));
        assert_eq!(record.headers[EVENT_TYPE], event.event_type.as_bytes());
    }
    wait_until_empty(&mut stack.redis).await;
}

#[tokio::test]
async fn moves_an_oversized_event_aside_and_delivers_the_one_behind_it() {
    let mut stack = RelayStack::start().await;
    let oversized = event("oversized", &vec![0; MAX_PRODUCE_BYTES]);
    let behind = event("behind", b"small");

    append(&mut stack.redis, &[oversized, behind]).await;
    let records = timeout(DELIVERY_LIMIT, stack.published(TOPIC, 1))
        .await
        .unwrap();

    assert_eq!(records.len(), 1);
    assert_eq!(records[0].key.as_deref(), Some(b"behind".as_slice()));
    wait_until_empty(&mut stack.redis).await;
    let dead: usize = stack.redis.xlen(DEAD_LETTER_STREAM).await.unwrap();
    assert_eq!(dead, 1);
}

fn event(key: &str, payload: &[u8]) -> OutboxEvent {
    OutboxEvent {
        topic: TOPIC.to_owned(),
        key: key.to_owned(),
        event_type: "relay.test.v1.Happened".to_owned(),
        payload: payload.to_vec(),
    }
}

async fn append(redis: &mut ConnectionManager, events: &[OutboxEvent]) {
    let mut pipeline = pipe();
    pipeline.atomic();
    for event in events {
        event.append_to(&mut pipeline);
    }
    pipeline.exec_async(redis).await.unwrap();
}

async fn wait_until_empty(redis: &mut ConnectionManager) {
    timeout(DELIVERY_LIMIT, async {
        while redis.xlen::<_, usize>(STREAM).await.unwrap() > 0 {
            sleep(Duration::from_millis(50)).await;
        }
    })
    .await
    .unwrap();
}
