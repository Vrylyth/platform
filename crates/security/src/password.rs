use std::{str::FromStr, sync::Arc};

use argon2::{
    Algorithm, Argon2, Params, Version,
    password_hash::{PasswordHasher as _, PasswordVerifier, phc::PasswordHash},
};
use serde::{Deserialize, Deserializer, de::Error};

use crate::{
    InvalidKey,
    cipher::decode_key,
    constants::{
        KEY_LEN,
        auth::{ARGON2_ITERATIONS, ARGON2_LANES, ARGON2_MEMORY_KIB},
    },
};

#[derive(Clone)]
pub struct PasswordHasher {
    pepper: Arc<[u8; KEY_LEN]>,
}

impl PasswordHasher {
    pub fn new(pepper: [u8; KEY_LEN]) -> Self {
        Self {
            pepper: Arc::new(pepper),
        }
    }

    pub fn hash(&self, password: &str) -> String {
        self.argon2()
            .hash_password(password.as_bytes())
            .expect(
                "Argon2 only fails for passwords larger than 4 GiB or without system randomness",
            )
            .to_string()
    }

    pub fn verify(&self, password: &str, hash: &str) -> bool {
        PasswordHash::new(hash).is_ok_and(|hash| {
            self.argon2()
                .verify_password(password.as_bytes(), &hash)
                .is_ok()
        })
    }

    fn argon2(&self) -> Argon2<'_> {
        let params = Params::new(ARGON2_MEMORY_KIB, ARGON2_ITERATIONS, ARGON2_LANES, None)
            .expect("the Argon2 parameters are valid constants");
        Argon2::new_with_secret(
            self.pepper.as_slice(),
            Algorithm::Argon2id,
            Version::V0x13,
            params,
        )
        .expect("a 32-byte pepper is within Argon2's limit")
    }
}

impl FromStr for PasswordHasher {
    type Err = InvalidKey;

    fn from_str(encoded: &str) -> Result<Self, Self::Err> {
        decode_key(encoded).map(Self::new)
    }
}

impl<'de> Deserialize<'de> for PasswordHasher {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        String::deserialize(deserializer)?
            .parse()
            .map_err(D::Error::custom)
    }
}
