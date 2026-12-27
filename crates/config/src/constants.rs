use std::time::Duration;

pub const SECTION_SEPARATOR: &str = "__";
#[cfg(feature = "attempts")]
pub const ATTEMPT_WINDOW: Duration = Duration::from_secs(15 * 60);
#[cfg(feature = "email")]
pub const EMAIL_MAX_BYTES: usize = 254;
pub const UPSTREAM_TIMEOUT: Duration = Duration::from_secs(15);
pub const SHUTDOWN_GRACE: Duration = UPSTREAM_TIMEOUT;
