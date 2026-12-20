use std::str::FromStr;

use aes_gcm::{
    Aes256Gcm, Nonce,
    aead::{Aead, AeadCore, KeyInit, OsRng, Payload},
};
use base64::{Engine, engine::general_purpose::STANDARD};
use serde::{Deserialize, Deserializer, de::Error};

use crate::constants::NONCE_LEN;

#[derive(Clone)]
pub struct PayloadCipher(Aes256Gcm);

#[derive(Debug, thiserror::Error)]
#[error("payload key must be 32 bytes encoded as base64")]
pub struct InvalidKey;

#[derive(Debug, thiserror::Error)]
#[error("sealed payload is corrupt, tampered with, or bound to a different context")]
pub struct UnsealError;

impl PayloadCipher {
    pub fn new(key: &[u8]) -> Result<Self, InvalidKey> {
        Aes256Gcm::new_from_slice(key)
            .map(Self)
            .map_err(|_| InvalidKey)
    }

    pub fn seal(&self, context: &[u8], plaintext: &[u8]) -> Vec<u8> {
        let nonce = Aes256Gcm::generate_nonce(&mut OsRng);
        let ciphertext = self
            .0
            .encrypt(
                &nonce,
                Payload {
                    msg: plaintext,
                    aad: context,
                },
            )
            .expect("AES-GCM only fails for inputs larger than 64 GiB");
        [nonce.as_slice(), &ciphertext].concat()
    }

    pub fn unseal(&self, context: &[u8], sealed: &[u8]) -> Result<Vec<u8>, UnsealError> {
        if sealed.len() < NONCE_LEN {
            return Err(UnsealError);
        }
        let (nonce, ciphertext) = sealed.split_at(NONCE_LEN);
        self.0
            .decrypt(
                Nonce::from_slice(nonce),
                Payload {
                    msg: ciphertext,
                    aad: context,
                },
            )
            .map_err(|_| UnsealError)
    }
}

impl FromStr for PayloadCipher {
    type Err = InvalidKey;

    fn from_str(encoded: &str) -> Result<Self, Self::Err> {
        let key = STANDARD.decode(encoded.trim()).map_err(|_| InvalidKey)?;
        Self::new(&key)
    }
}

impl<'de> Deserialize<'de> for PayloadCipher {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        String::deserialize(deserializer)?
            .parse()
            .map_err(D::Error::custom)
    }
}
