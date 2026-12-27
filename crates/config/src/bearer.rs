use axum::{
    extract::FromRequestParts,
    http::{header::AUTHORIZATION, request::Parts},
};
use tonic::{
    Request,
    metadata::{Ascii, MetadataValue},
};

use crate::{Error, FromCall};

#[derive(Clone)]
pub struct BearerToken(MetadataValue<Ascii>);

impl BearerToken {
    fn new(header: &[u8]) -> Option<Self> {
        let value = MetadataValue::try_from(header).ok()?;
        let token = Self(value);
        token.secret().is_some().then_some(token)
    }

    pub fn secret(&self) -> Option<&str> {
        let (scheme, token) = self.0.to_str().ok()?.split_once(' ')?;
        scheme.eq_ignore_ascii_case("bearer").then(|| token.trim())
    }

    pub fn with<M>(self, message: M) -> Request<M> {
        let mut request = Request::new(message);
        request
            .metadata_mut()
            .insert(AUTHORIZATION.as_str(), self.0);
        request
    }
}

#[allow(clippy::unused_async_trait_impl)]
impl<S: Sync> FromRequestParts<S> for BearerToken {
    type Rejection = Error;

    async fn from_request_parts(parts: &mut Parts, _state: &S) -> Result<Self, Error> {
        parts
            .headers
            .get(AUTHORIZATION)
            .and_then(|header| Self::new(header.as_bytes()))
            .ok_or(Error::Unauthenticated)
    }
}

impl FromCall for BearerToken {
    fn from_call<M>(request: &Request<M>) -> Result<Self, Error> {
        request
            .metadata()
            .get(AUTHORIZATION.as_str())
            .and_then(|header| Self::new(header.as_bytes()))
            .ok_or(Error::Unauthenticated)
    }
}
