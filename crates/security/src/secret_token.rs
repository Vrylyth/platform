use aws_lc_rs::{digest, rand};
use uuid::Uuid;

use crate::{
    PayloadCipher, UnsealError,
    constants::auth::{SECRET_LEN, SECRET_TOKEN_CONTEXT, TENANT_LEN},
};

pub struct SecretToken([u8; TENANT_LEN + SECRET_LEN]);

impl SecretToken {
    pub fn generate(tenant: Uuid) -> Self {
        let mut token = [0; TENANT_LEN + SECRET_LEN];
        token[..TENANT_LEN].copy_from_slice(tenant.as_bytes());
        rand::fill(&mut token[TENANT_LEN..]).expect("the system provides randomness");
        Self(token)
    }

    pub fn tenant(&self) -> Uuid {
        let mut tenant = [0; TENANT_LEN];
        tenant.copy_from_slice(&self.0[..TENANT_LEN]);
        Uuid::from_bytes(tenant)
    }

    pub fn hash(&self) -> Vec<u8> {
        digest::digest(&digest::SHA256, &self.0).as_ref().to_vec()
    }

    pub fn seal(&self, secret: &PayloadCipher) -> String {
        secret.seal_token(SECRET_TOKEN_CONTEXT, &self.0)
    }

    pub fn unseal(secret: &PayloadCipher, sealed: &str) -> Result<Self, UnsealError> {
        secret
            .unseal_token(SECRET_TOKEN_CONTEXT, sealed)?
            .try_into()
            .map(Self)
            .map_err(|_| UnsealError)
    }
}
