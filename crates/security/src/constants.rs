pub const KEY_LEN: usize = 32;
pub const NONCE_LEN: usize = 12;
pub const FRAME_HEADER_LEN: usize = 5;
pub const UNCOMPRESSED: u8 = 0;
pub const REQUEST_CONTEXT: &str = "#request";
pub const RESPONSE_CONTEXT: &str = "#response";

#[cfg(feature = "auth")]
pub mod auth {
    pub const ARGON2_MEMORY_KIB: u32 = 19 * 1024;
    pub const ARGON2_ITERATIONS: u32 = 2;
    pub const ARGON2_LANES: u32 = 1;
    pub const ACCESS_TOKEN_CONTEXT: &[u8] = b"access-token";
    pub const SECRET_TOKEN_CONTEXT: &[u8] = b"secret-token";
    pub const TOKEN_ISSUER: &str = "core";
    pub const TOKEN_AUDIENCE: &str = "platform";
    pub const ROLE_OWNER: &str = "owner";
    pub const ROLE_ADMINISTRATOR: &str = "administrator";
    pub const ROLE_MEMBER: &str = "member";
    pub const SECRET_LEN: usize = 32;
    pub const TENANT_LEN: usize = 16;
}
