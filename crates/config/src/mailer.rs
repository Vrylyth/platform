use platform_security::{PayloadCipher, Tls};
use protos::core::email::v1::{
    SendRequest, email_service_client::EmailServiceClient, send_request::Email,
};
use tokio::spawn;
use tonic::transport::Error;
use tracing::error;

use crate::{SealedChannel, channel};

#[derive(Clone)]
pub struct Mailer(EmailServiceClient<SealedChannel>);

impl Mailer {
    pub fn connect(url: &str, tls: &Tls, cipher: &PayloadCipher) -> Result<Self, Error> {
        Ok(Self(EmailServiceClient::new(channel(url, tls, cipher)?)))
    }

    pub fn send(&self, to: &str, email: Email) {
        let mut client = self.0.clone();
        let request = SendRequest {
            to: to.to_owned(),
            email: Some(email),
        };
        spawn(async move {
            if let Err(status) = client.send(request).await {
                error!(code = ?status.code(), message = status.message(), "sending an email failed");
            }
        });
    }
}
