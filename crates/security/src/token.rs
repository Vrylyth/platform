use std::{path::PathBuf, time::Duration};

use jsonwebtoken::{
    Algorithm, DecodingKey, EncodingKey, Header, Validation, decode, encode, errors::Error,
    get_current_timestamp,
};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::{
    PayloadCipher, UnsealError,
    constants::auth::{ACCESS_TOKEN_CONTEXT, TOKEN_AUDIENCE, TOKEN_ISSUER},
    tls::{TlsError, read},
};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Identity {
    #[serde(rename = "sub")]
    pub user: Uuid,
    pub tenant: Uuid,
    pub role: String,
    pub email: String,
}

#[derive(Serialize, Deserialize)]
struct Claims {
    iss: String,
    aud: String,
    iat: u64,
    exp: u64,
    #[serde(flatten)]
    identity: Identity,
}

#[derive(Debug, thiserror::Error)]
pub enum TokenError {
    #[error(transparent)]
    Read(#[from] TlsError),
    #[error(transparent)]
    Sealed(#[from] UnsealError),
    #[error("invalid token or token key")]
    Token(#[from] Error),
}

#[derive(Clone, Deserialize)]
#[serde(try_from = "PathBuf")]
pub struct TokenSigner(EncodingKey);

#[derive(Clone, Deserialize)]
#[serde(try_from = "PathBuf")]
pub struct TokenVerifier(DecodingKey);

impl TokenSigner {
    pub fn from_pem(private_key: &[u8]) -> Result<Self, TokenError> {
        Ok(Self(EncodingKey::from_ed_pem(private_key)?))
    }

    pub fn issue(
        &self,
        secret: &PayloadCipher,
        identity: Identity,
        ttl: Duration,
    ) -> Result<String, TokenError> {
        let now = get_current_timestamp();
        let claims = Claims {
            iss: TOKEN_ISSUER.to_owned(),
            aud: TOKEN_AUDIENCE.to_owned(),
            iat: now,
            exp: now + ttl.as_secs(),
            identity,
        };
        let signed = encode(&Header::new(Algorithm::EdDSA), &claims, &self.0)?;
        Ok(secret.seal_token(ACCESS_TOKEN_CONTEXT, signed.as_bytes()))
    }
}

impl TokenVerifier {
    pub fn from_pem(public_key: &[u8]) -> Result<Self, TokenError> {
        Ok(Self(DecodingKey::from_ed_pem(public_key)?))
    }

    pub fn verify(&self, secret: &PayloadCipher, token: &str) -> Result<Identity, TokenError> {
        let signed = secret.unseal_token(ACCESS_TOKEN_CONTEXT, token)?;
        let mut validation = Validation::new(Algorithm::EdDSA);
        validation.set_issuer(&[TOKEN_ISSUER]);
        validation.set_audience(&[TOKEN_AUDIENCE]);
        validation.set_required_spec_claims(&["exp", "iss", "aud", "sub"]);
        validation.leeway = 0;
        Ok(decode::<Claims>(&signed, &self.0, &validation)?
            .claims
            .identity)
    }
}

impl TryFrom<PathBuf> for TokenSigner {
    type Error = TokenError;

    fn try_from(path: PathBuf) -> Result<Self, TokenError> {
        Self::from_pem(&read(&path)?)
    }
}

impl TryFrom<PathBuf> for TokenVerifier {
    type Error = TokenError;

    fn try_from(path: PathBuf) -> Result<Self, TokenError> {
        Self::from_pem(&read(&path)?)
    }
}
