use std::time::Duration;

pub const SIGNATURE: &str = "datasignature";
pub const MAX_CONNECTIONS: u32 = 10;
pub const ACQUIRE_TIMEOUT: Duration = Duration::from_secs(5);
