use std::time::Duration;

pub const GROUP: &str = "outbox-relay";
pub const FROM_STREAM_START: &str = "0";
pub const BATCH_SIZE: usize = 100;
pub const BLOCK: Duration = Duration::from_secs(5);
pub const RESPONSE_TIMEOUT: Duration = Duration::from_secs(10);
pub const RETRY_DELAY: Duration = Duration::from_secs(2);
pub const CLAIM_MIN_IDLE: Duration = Duration::from_secs(60);
pub const CLAIM_INTERVAL: Duration = Duration::from_secs(30);
pub const CLAIM_SCAN_DONE: &str = "0-0";
pub const TOPIC_PARTITION: i32 = 0;
pub const TOPIC_PARTITIONS: i32 = 1;
pub const DEAD_LETTER_MAXLEN: usize = 100;
pub const MAX_PRODUCE_BYTES: usize = 512 * 1024;
pub const CREATE_TOPIC_TIMEOUT_MS: i32 = 10_000;
pub const GROUP_EXISTS: &str = "BUSYGROUP";
