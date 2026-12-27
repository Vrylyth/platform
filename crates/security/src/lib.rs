mod cipher;
mod constants;
mod grpc_seal;
mod tls;

#[cfg(feature = "database")]
mod data_key;
#[cfg(feature = "auth")]
mod password;
#[cfg(feature = "auth")]
mod secret_token;
#[cfg(feature = "auth")]
mod token;

pub use cipher::{InvalidKey, PayloadCipher, UnsealError};
pub use grpc_seal::{GrpcSeal, SealedGrpc};
pub use tls::{Tls, TlsConfig, TlsError, init_crypto};

#[cfg(feature = "auth")]
pub use constants::auth::{ROLE_ADMINISTRATOR, ROLE_MEMBER, ROLE_OWNER};
#[cfg(feature = "database")]
pub use data_key::{DataKey, InvalidSignature, Row};
#[cfg(feature = "auth")]
pub use password::PasswordHasher;
#[cfg(feature = "auth")]
pub use secret_token::SecretToken;
#[cfg(feature = "auth")]
pub use token::{Identity, TokenError, TokenSigner, TokenVerifier};
