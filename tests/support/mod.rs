mod relay;

pub use relay::RelayStack;

use platform_security::Tls;
use rcgen::{BasicConstraints, CertificateParams, DnType, IsCa, Issuer, KeyPair, KeyUsagePurpose};
use testcontainers::{
    ContainerAsync, GenericImage, ImageExt,
    core::{IntoContainerPort, WaitFor},
    runners::AsyncRunner,
};

const LOCAL_NAMES: [&str; 2] = ["127.0.0.1", "localhost"];
const REDIS_PORT: u16 = 6379;

async fn start_redis(tls: &Tls) -> ContainerAsync<GenericImage> {
    GenericImage::new("redis", "7.4-alpine")
        .with_exposed_port(REDIS_PORT.tcp())
        .with_wait_for(WaitFor::message_on_stdout("Ready to accept connections"))
        .with_copy_to("/tls/ca.crt", tls.ca.clone())
        .with_copy_to("/tls/redis.crt", tls.cert.clone())
        .with_copy_to("/tls/redis.key", tls.key.clone())
        .with_cmd([
            "redis-server",
            "--port",
            "0",
            "--tls-port",
            "6379",
            "--tls-cert-file",
            "/tls/redis.crt",
            "--tls-key-file",
            "/tls/redis.key",
            "--tls-ca-cert-file",
            "/tls/ca.crt",
            "--tls-auth-clients",
            "yes",
        ])
        .start()
        .await
        .unwrap()
}

fn issue_tls() -> Tls {
    let ca_key = KeyPair::generate().unwrap();
    let mut ca_params = CertificateParams::new(Vec::<String>::new()).unwrap();
    ca_params
        .distinguished_name
        .push(DnType::CommonName, "platform test CA");
    ca_params.is_ca = IsCa::Ca(BasicConstraints::Unconstrained);
    ca_params.key_usages = vec![
        KeyUsagePurpose::KeyCertSign,
        KeyUsagePurpose::DigitalSignature,
    ];
    let ca_cert = ca_params.self_signed(&ca_key).unwrap();
    let issuer = Issuer::new(ca_params, ca_key);

    let key = KeyPair::generate().unwrap();
    let cert = CertificateParams::new(LOCAL_NAMES.map(String::from).to_vec())
        .unwrap()
        .signed_by(&key, &issuer)
        .unwrap();

    Tls {
        ca: ca_cert.pem().into_bytes(),
        cert: cert.pem().into_bytes(),
        key: key.serialize_pem().into_bytes(),
    }
}
