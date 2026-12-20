use reqwest::{
    Certificate, Client, Method, Url,
    header::{AUTHORIZATION, HeaderMap, HeaderValue},
};
use serde::Deserialize;

use crate::constants::{API_ROOT, REQUEST_TIMEOUT, TOKEN_SCHEME};

use crate::{Endpoint, ProxmoxError};

#[derive(Clone)]
pub struct ProxmoxClient {
    http: Client,
    api: Url,
}

#[derive(Deserialize)]
struct Envelope<T> {
    data: T,
}

impl ProxmoxClient {
    pub fn new(
        base: &Url,
        token_id: &str,
        token_secret: &str,
        ca_pem: Option<&[u8]>,
    ) -> Result<Self, ProxmoxError> {
        let mut authorization =
            HeaderValue::try_from(format!("{TOKEN_SCHEME}={token_id}={token_secret}"))
                .map_err(|_| ProxmoxError::Config("token contains invalid characters".into()))?;
        authorization.set_sensitive(true);

        let mut builder = Client::builder()
            .https_only(true)
            .timeout(REQUEST_TIMEOUT)
            .default_headers(HeaderMap::from_iter([(AUTHORIZATION, authorization)]));
        if let Some(pem) = ca_pem {
            builder = builder.add_root_certificate(Certificate::from_pem(pem)?);
        }

        let api = base
            .join(API_ROOT)
            .map_err(|error| ProxmoxError::Config(error.to_string()))?;

        Ok(Self {
            http: builder.build()?,
            api,
        })
    }

    pub async fn fetch<E: Endpoint>(&self, endpoint: &E) -> Result<E::Response, ProxmoxError> {
        let path = endpoint.path();
        let url = self
            .api
            .join(&path)
            .map_err(|error| ProxmoxError::Config(error.to_string()))?;
        let requested = path.split('?').next().unwrap_or_default();
        if url.path().strip_prefix(self.api.path()) != Some(requested) {
            return Err(ProxmoxError::Path(path));
        }
        let params = endpoint.params();
        let request = self.http.request(E::METHOD, url);
        let request = match (params.is_empty(), E::METHOD) {
            (true, _) => request,
            (false, Method::GET | Method::DELETE) => request.query(&params),
            (false, _) => request.form(&params),
        };
        let response = request.send().await?;
        if !response.status().is_success() {
            return Err(ProxmoxError::Status(response.status()));
        }
        Ok(response.json::<Envelope<E::Response>>().await?.data)
    }
}
