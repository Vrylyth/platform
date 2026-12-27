use std::time::Duration;

use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use platform_security::{
    DataKey, Identity, PasswordHasher, PayloadCipher, ROLE_OWNER, Row, SecretToken, TokenSigner,
    TokenVerifier,
};
use rcgen::{KeyPair, PKCS_ED25519};
use uuid::Uuid;

const PASSWORD: &str = "correct horse battery staple";

#[test]
fn hashes_with_argon2id_and_a_fresh_salt_each_time() {
    let hasher = PasswordHasher::new([1; 32]);

    let (first, second) = (hasher.hash(PASSWORD), hasher.hash(PASSWORD));

    assert!(first.starts_with("$argon2id$v=19$m=19456,t=2,p=1$"));
    assert_ne!(first, second);
    assert!(hasher.verify(PASSWORD, &first));
    assert!(!hasher.verify("wrong", &first));
}

#[test]
fn needs_the_pepper_to_verify_a_password() {
    let hash = PasswordHasher::new([1; 32]).hash(PASSWORD);

    assert!(!PasswordHasher::new([2; 32]).verify(PASSWORD, &hash));
}

fn token_keys() -> (TokenSigner, TokenVerifier) {
    let key = KeyPair::generate_for(&PKCS_ED25519).unwrap();
    (
        TokenSigner::from_pem(key.serialize_pem().as_bytes()).unwrap(),
        TokenVerifier::from_pem(key.public_key_pem().as_bytes()).unwrap(),
    )
}

fn secret(byte: u8) -> PayloadCipher {
    PayloadCipher::new(&[byte; 32]).unwrap()
}

fn identity() -> Identity {
    Identity {
        user: Uuid::from_u128(1),
        tenant: Uuid::from_u128(2),
        role: ROLE_OWNER.to_owned(),
        email: "ada@example.com".to_owned(),
    }
}

#[test]
fn reads_an_access_token_only_with_the_secret() {
    let (signer, verifier) = token_keys();

    let token = signer
        .issue(&secret(1), identity(), Duration::from_secs(60))
        .unwrap();

    assert_eq!(verifier.verify(&secret(1), &token).unwrap(), identity());
    assert!(verifier.verify(&secret(2), &token).is_err());
    let bytes = URL_SAFE_NO_PAD.decode(&token).unwrap();
    assert!(!String::from_utf8_lossy(&bytes).contains("eyJ"));
}

#[test]
fn refuses_tokens_that_are_expired_or_signed_by_another_key() {
    let (signer, verifier) = token_keys();
    let (other, _) = token_keys();
    let issue = |signer: &TokenSigner, ttl| {
        signer
            .issue(&secret(1), identity(), Duration::from_secs(ttl))
            .unwrap()
    };

    let expired = issue(&signer, 0);
    std::thread::sleep(Duration::from_secs(1));

    assert!(verifier.verify(&secret(1), &expired).is_err());
    assert!(verifier.verify(&secret(1), &issue(&other, 60)).is_err());
}

#[test]
fn round_trips_a_secret_token_and_its_tenant() {
    let token = SecretToken::generate(Uuid::from_u128(7));

    let sealed = token.seal(&secret(1));
    let parsed = SecretToken::unseal(&secret(1), &sealed).unwrap();

    assert_eq!(parsed.tenant(), Uuid::from_u128(7));
    assert_eq!(parsed.hash(), token.hash());
    assert!(SecretToken::unseal(&secret(1), "short").is_err());
    assert!(SecretToken::unseal(&secret(2), &sealed).is_err());
    let bytes = URL_SAFE_NO_PAD.decode(&sealed).unwrap();
    let tenant = Uuid::from_u128(7);
    assert!(!bytes.windows(16).any(|part| part == tenant.as_bytes()));
}

#[test]
fn detects_every_kind_of_row_edit() {
    let key = DataKey::new([3; 32]);
    let signature = key.sign(&Row::new("users").field("ab").field("c"));

    key.verify(&Row::new("users").field("ab").field("c"), &signature)
        .unwrap();
    for edited in [
        Row::new("users").field("ab").field("d"),
        Row::new("users").field("a").field("bc"),
        Row::new("admins").field("ab").field("c"),
        Row::new("users").field("ab"),
    ] {
        assert!(key.verify(&edited, &signature).is_err());
    }
}

#[test]
fn opens_a_sealed_value_only_in_its_own_row_and_column() {
    let key = DataKey::new([3; 32]);
    let sealed = key.seal("users.email", b"1", b"a@example.com");

    assert_eq!(
        key.unseal_text("users.email", b"1", &sealed).unwrap(),
        "a@example.com"
    );
    assert!(key.unseal("users.email", b"2", &sealed).is_err());
    assert!(key.unseal("users.name", b"1", &sealed).is_err());
}
