use serde::Deserialize;
use std::{
    fs,
    path::{Path, PathBuf},
    sync::Arc,
};

use redis::{Client, ClientTlsConfig, RedisResult, TlsCertificates};
use rskafka::client::{Client as KafkaClient, ClientBuilder, error::Error as KafkaError};
use rustls::{ClientConfig, RootCertStore, crypto::aws_lc_rs::default_provider};
use rustls_pki_types::{CertificateDer, PrivateKeyDer, pem::PemObject};
#[cfg(feature = "database")]
use sqlx::postgres::{PgConnectOptions, PgSslMode};
use tonic::transport::{
    Certificate, ClientTlsConfig as GrpcClientTlsConfig, Identity, ServerTlsConfig,
};

#[derive(Deserialize)]
pub struct TlsConfig {
    pub ca: PathBuf,
    pub cert: PathBuf,
    pub key: PathBuf,
}

#[derive(Debug, thiserror::Error)]
pub enum TlsError {
    #[error("cannot read {path}")]
    Read {
        path: PathBuf,
        source: std::io::Error,
    },
    #[error("invalid PEM")]
    Pem(#[from] rustls_pki_types::pem::Error),
    #[error("invalid TLS configuration")]
    Rustls(#[from] rustls::Error),
    #[error("cannot connect to Kafka")]
    Kafka(#[from] KafkaError),
}

#[derive(Clone, Deserialize)]
#[serde(try_from = "TlsConfig")]
pub struct Tls {
    pub ca: Vec<u8>,
    pub cert: Vec<u8>,
    pub key: Vec<u8>,
}

pub fn init_crypto() {
    let _already_installed = default_provider().install_default();
}

impl TryFrom<TlsConfig> for Tls {
    type Error = TlsError;

    fn try_from(config: TlsConfig) -> Result<Self, TlsError> {
        init_crypto();
        Ok(Self {
            ca: read(&config.ca)?,
            cert: read(&config.cert)?,
            key: read(&config.key)?,
        })
    }
}

impl Tls {
    #[must_use]
    pub fn grpc_server(&self) -> ServerTlsConfig {
        ServerTlsConfig::new()
            .identity(self.identity())
            .client_ca_root(Certificate::from_pem(&self.ca))
    }

    #[must_use]
    pub fn grpc_client(&self) -> GrpcClientTlsConfig {
        GrpcClientTlsConfig::new()
            .ca_certificate(Certificate::from_pem(&self.ca))
            .identity(self.identity())
    }

    fn identity(&self) -> Identity {
        Identity::from_pem(&self.cert, &self.key)
    }

    pub fn redis(&self, url: &str) -> RedisResult<Client> {
        Client::build_with_tls(
            url,
            TlsCertificates {
                client_tls: Some(ClientTlsConfig {
                    client_cert: self.cert.clone(),
                    client_key: self.key.clone(),
                }),
                root_cert: Some(self.ca.clone()),
            },
        )
    }

    #[cfg(feature = "database")]
    pub fn postgres(&self, url: &str) -> Result<PgConnectOptions, sqlx::Error> {
        Ok(url
            .parse::<PgConnectOptions>()?
            .ssl_mode(PgSslMode::VerifyFull)
            .ssl_root_cert_from_pem(self.ca.clone())
            .ssl_client_cert_from_pem(&self.cert)
            .ssl_client_key_from_pem(&self.key))
    }

    pub async fn kafka(&self, brokers: Vec<String>) -> Result<KafkaClient, TlsError> {
        Ok(ClientBuilder::new(brokers)
            .tls_config(self.rustls_client()?)
            .build()
            .await?)
    }

    pub fn rustls_client(&self) -> Result<Arc<ClientConfig>, TlsError> {
        let mut roots = RootCertStore::empty();
        for certificate in CertificateDer::pem_slice_iter(&self.ca) {
            roots.add(certificate?)?;
        }
        let chain = CertificateDer::pem_slice_iter(&self.cert).collect::<Result<Vec<_>, _>>()?;
        let key = PrivateKeyDer::from_pem_slice(&self.key)?;
        let config = ClientConfig::builder_with_provider(Arc::new(default_provider()))
            .with_safe_default_protocol_versions()?
            .with_root_certificates(roots)
            .with_client_auth_cert(chain, key)?;
        Ok(Arc::new(config))
    }
}

pub(crate) fn read(path: &Path) -> Result<Vec<u8>, TlsError> {
    fs::read(path).map_err(|source| TlsError::Read {
        path: path.to_owned(),
        source,
    })
}
