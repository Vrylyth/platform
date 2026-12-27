use std::error::Error as StdError;
use tracing::{error, warn};

use axum::{
    Json,
    http::StatusCode,
    response::{IntoResponse, Response},
};
use serde_json::json;
use tonic::{Code, Status};

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("{0} is unavailable")]
    Unavailable(&'static str),
    #[error("upstream timed out")]
    Timeout,
    #[error("{0} not found")]
    NotFound(String),
    #[error("{0}")]
    InvalidArgument(String),
    #[error("not authenticated")]
    Unauthenticated,
    #[error("{0}")]
    Forbidden(&'static str),
    #[error("too many requests")]
    TooManyRequests,
    #[error("upstream failed")]
    Upstream,
}

impl Error {
    pub fn unavailable(dependency: &'static str, cause: &dyn StdError) -> Self {
        error!(dependency, cause = %chain(cause), "dependency unavailable");
        Self::Unavailable(dependency)
    }
}

impl From<Status> for Error {
    fn from(status: Status) -> Self {
        warn!(code = ?status.code(), message = status.message(), "upstream call failed");
        match status.code() {
            Code::Unavailable => Self::Unavailable("upstream"),
            Code::DeadlineExceeded => Self::Timeout,
            Code::NotFound => Self::NotFound(status.message().to_owned()),
            Code::InvalidArgument => Self::InvalidArgument(status.message().to_owned()),
            Code::Unauthenticated => Self::Unauthenticated,
            Code::FailedPrecondition => Self::Forbidden("refused by upstream"),
            Code::ResourceExhausted => Self::TooManyRequests,
            _ => Self::Upstream,
        }
    }
}

impl From<Error> for Status {
    fn from(error: Error) -> Self {
        let message = error.to_string();
        match error {
            Error::Unavailable(_) => Self::unavailable(message),
            Error::Timeout => Self::deadline_exceeded(message),
            Error::NotFound(_) => Self::not_found(message),
            Error::InvalidArgument(_) => Self::invalid_argument(message),
            Error::Unauthenticated => Self::unauthenticated(message),
            Error::Forbidden(_) => Self::failed_precondition(message),
            Error::TooManyRequests => Self::resource_exhausted(message),
            Error::Upstream => Self::unknown(message),
        }
    }
}

impl IntoResponse for Error {
    fn into_response(self) -> Response {
        let status = match self {
            Self::Unavailable(_) => StatusCode::SERVICE_UNAVAILABLE,
            Self::Timeout => StatusCode::GATEWAY_TIMEOUT,
            Self::NotFound(_) => StatusCode::NOT_FOUND,
            Self::InvalidArgument(_) => StatusCode::BAD_REQUEST,
            Self::Unauthenticated => StatusCode::UNAUTHORIZED,
            Self::Forbidden(_) => StatusCode::FORBIDDEN,
            Self::TooManyRequests => StatusCode::TOO_MANY_REQUESTS,
            Self::Upstream => StatusCode::BAD_GATEWAY,
        };
        let reason = status.canonical_reason().unwrap_or_default();
        (status, Json(json!({ "error": reason }))).into_response()
    }
}

fn chain(error: &dyn StdError) -> String {
    let mut message = error.to_string();
    let mut source = error.source();
    while let Some(cause) = source {
        message.push_str(": ");
        message.push_str(&cause.to_string());
        source = cause.source();
    }
    message
}
