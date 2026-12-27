use platform_security::{Identity, PayloadCipher, ROLE_OWNER, TokenVerifier};
use tonic::{Request, Status, service::Interceptor};

use crate::{BearerToken, Error, FromCall};

#[derive(Clone)]
pub struct Authenticate {
    verifier: TokenVerifier,
    secret: PayloadCipher,
}

pub struct Account(pub Identity);

impl Authenticate {
    pub fn new(verifier: TokenVerifier, secret: PayloadCipher) -> Self {
        Self { verifier, secret }
    }
}

impl Interceptor for Authenticate {
    fn call(&mut self, mut request: Request<()>) -> Result<Request<()>, Status> {
        let identity = BearerToken::from_call(&request)
            .ok()
            .and_then(|token| self.verifier.verify(&self.secret, token.secret()?).ok());
        if let Some(identity) = identity {
            request.extensions_mut().insert(identity);
        }
        Ok(request)
    }
}

impl FromCall for Identity {
    fn from_call<M>(request: &Request<M>) -> Result<Self, Error> {
        request
            .extensions()
            .get()
            .cloned()
            .ok_or(Error::Unauthenticated)
    }
}

impl FromCall for Account {
    fn from_call<M>(request: &Request<M>) -> Result<Self, Error> {
        let identity = Identity::from_call(request)?;
        if identity.role != ROLE_OWNER {
            return Err(Error::Forbidden("this needs the account's own token"));
        }
        Ok(Self(identity))
    }
}
