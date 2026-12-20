use std::time::Duration;

pub const STREAM: &str = "outbox";
pub const TOPIC: &str = "topic";
pub const KEY: &str = "key";
pub const EVENT_TYPE: &str = "type";
pub const PAYLOAD: &str = "payload";
pub const DEAD_LETTER_STREAM: &str = "outbox:dead";
pub const LOCK_SUFFIX: &str = ":lock";
pub const VERSION_SUFFIX: &str = ":version";
pub const REFRESH_LOCK_TTL: Duration = Duration::from_secs(12);
pub const REFRESH_POLL: Duration = Duration::from_millis(50);
pub const REFRESH_FAILED_SUFFIX: &str = ":failed";
pub const REFRESH_FAILED_TTL: Duration = Duration::from_secs(1);
pub const REDIS_TIMEOUT: Duration = Duration::from_secs(2);
