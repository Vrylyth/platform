use std::str::FromStr;

use aws_lc_rs::hmac::{self, HMAC_SHA256};
use serde::{Deserialize, Deserializer, de::Error};

use crate::{InvalidKey, PayloadCipher, UnsealError, cipher::decode_key, constants::KEY_LEN};

#[derive(Clone)]
pub struct DataKey {
    cipher: PayloadCipher,
    index: hmac::Key,
    signature: hmac::Key,
}

#[derive(Debug, thiserror::Error)]
#[error("row signature does not match, the row was changed outside the service")]
pub struct InvalidSignature;

pub struct Row(Vec<u8>);

impl Row {
    pub fn new(table: &str) -> Self {
        Self(Vec::new()).field(table)
    }

    #[must_use]
    pub fn field(mut self, value: impl AsRef<[u8]>) -> Self {
        let value = value.as_ref();
        self.0.extend((value.len() as u64).to_be_bytes());
        self.0.extend(value);
        self
    }
}

impl DataKey {
    pub fn new(key: [u8; KEY_LEN]) -> Self {
        let master = hmac::Key::new(HMAC_SHA256, &key);
        let derive = |purpose: &str| hmac::sign(&master, purpose.as_bytes());
        Self {
            cipher: PayloadCipher::new(derive("seal").as_ref())
                .expect("HMAC-SHA256 yields a 32-byte key"),
            index: hmac::Key::new(HMAC_SHA256, derive("index").as_ref()),
            signature: hmac::Key::new(HMAC_SHA256, derive("signature").as_ref()),
        }
    }

    pub fn seal(&self, column: &str, id: impl AsRef<[u8]>, value: impl AsRef<[u8]>) -> Vec<u8> {
        self.cipher
            .seal(&Row::new(column).field(id).0, value.as_ref())
    }

    pub fn unseal(
        &self,
        column: &str,
        id: impl AsRef<[u8]>,
        sealed: &[u8],
    ) -> Result<Vec<u8>, UnsealError> {
        self.cipher.unseal(&Row::new(column).field(id).0, sealed)
    }

    pub fn unseal_text(
        &self,
        column: &str,
        id: impl AsRef<[u8]>,
        sealed: &[u8],
    ) -> Result<String, UnsealError> {
        String::from_utf8(self.unseal(column, id, sealed)?).map_err(|_| UnsealError)
    }

    pub fn index(&self, column: &str, value: impl AsRef<[u8]>) -> Vec<u8> {
        let input = Row::new(column).field(value).0;
        hmac::sign(&self.index, &input).as_ref().to_vec()
    }

    pub fn sign(&self, row: &Row) -> Vec<u8> {
        hmac::sign(&self.signature, &row.0).as_ref().to_vec()
    }

    pub fn verify(&self, row: &Row, signature: &[u8]) -> Result<(), InvalidSignature> {
        hmac::verify(&self.signature, &row.0, signature).map_err(|_| InvalidSignature)
    }
}

impl FromStr for DataKey {
    type Err = InvalidKey;

    fn from_str(encoded: &str) -> Result<Self, Self::Err> {
        decode_key(encoded).map(Self::new)
    }
}

impl<'de> Deserialize<'de> for DataKey {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        String::deserialize(deserializer)?
            .parse()
            .map_err(D::Error::custom)
    }
}
