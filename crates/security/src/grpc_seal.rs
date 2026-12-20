use std::{
    future::Future,
    mem,
    pin::Pin,
    task::{Context, Poll},
};

use bytes::{Buf, BufMut, Bytes, BytesMut};
use http::{HeaderMap, Request, Response, header::CONTENT_LENGTH};
use http_body_util::{BodyExt, Full};
use tonic::{Status, body::Body};
use tower::{BoxError, Layer, Service};

use crate::PayloadCipher;

use crate::constants::{FRAME_HEADER_LEN, REQUEST_CONTEXT, RESPONSE_CONTEXT, UNCOMPRESSED};

#[derive(Clone, Copy)]
enum Side {
    Client,
    Server,
}

#[derive(Clone)]
pub struct GrpcSeal {
    cipher: PayloadCipher,
    side: Side,
}

#[derive(Clone)]
pub struct SealedGrpc<S> {
    inner: S,
    seal: GrpcSeal,
}

impl GrpcSeal {
    #[must_use]
    pub fn client(cipher: PayloadCipher) -> Self {
        Self {
            cipher,
            side: Side::Client,
        }
    }

    #[must_use]
    pub fn server(cipher: PayloadCipher) -> Self {
        Self {
            cipher,
            side: Side::Server,
        }
    }

    fn outgoing(&self, context: &str, messages: &Bytes) -> Result<Bytes, Status> {
        map_messages(messages, |message| {
            Ok(self.cipher.seal(context.as_bytes(), message))
        })
    }

    fn incoming(&self, context: &str, messages: &Bytes) -> Result<Bytes, Status> {
        map_messages(messages, |message| {
            self.cipher
                .unseal(context.as_bytes(), message)
                .map_err(|_| {
                    Status::permission_denied("gRPC message is not sealed with the platform key")
                })
        })
    }

    fn request(&self, context: &str, messages: &Bytes) -> Result<Bytes, Status> {
        match self.side {
            Side::Client => self.outgoing(context, messages),
            Side::Server => self.incoming(context, messages),
        }
    }

    fn response(&self, context: &str, messages: &Bytes) -> Result<Bytes, Status> {
        match self.side {
            Side::Client => self.incoming(context, messages),
            Side::Server => self.outgoing(context, messages),
        }
    }
}

impl<S> Layer<S> for GrpcSeal {
    type Service = SealedGrpc<S>;

    fn layer(&self, inner: S) -> Self::Service {
        SealedGrpc {
            inner,
            seal: self.clone(),
        }
    }
}

impl<S, B> Service<Request<Body>> for SealedGrpc<S>
where
    S: Service<Request<Body>, Response = Response<B>> + Clone + Send + 'static,
    S::Future: Send,
    B: http_body::Body<Data = Bytes> + Send + 'static,
    B::Error: Into<BoxError>,
{
    type Response = Response<Body>;
    type Error = S::Error;
    type Future = Pin<Box<dyn Future<Output = Result<Self::Response, Self::Error>> + Send>>;

    fn poll_ready(&mut self, cx: &mut Context<'_>) -> Poll<Result<(), Self::Error>> {
        self.inner.poll_ready(cx)
    }

    fn call(&mut self, request: Request<Body>) -> Self::Future {
        let ready = self.inner.clone();
        let mut inner = mem::replace(&mut self.inner, ready);
        let seal = self.seal.clone();
        Box::pin(async move {
            let path = request.uri().path().to_owned();
            let (mut parts, body) = request.into_parts();
            let request_body = match collect(body).await {
                Ok((messages, _)) => seal.request(&format!("{path}{REQUEST_CONTEXT}"), &messages),
                Err(status) => Err(status),
            };
            let request_body = match request_body {
                Ok(messages) => messages,
                Err(status) => return Ok(status.into_http()),
            };
            parts.headers.remove(CONTENT_LENGTH);

            let response = inner
                .call(Request::from_parts(
                    parts,
                    Body::new(Full::new(request_body)),
                ))
                .await?;

            let (mut parts, body) = response.into_parts();
            let sealed = match collect(body).await {
                Ok((messages, trailers)) => seal
                    .response(&format!("{path}{RESPONSE_CONTEXT}"), &messages)
                    .map(|messages| (messages, trailers)),
                Err(status) => Err(status),
            };
            let (messages, trailers) = match sealed {
                Ok(sealed) => sealed,
                Err(status) => return Ok(status.into_http()),
            };
            parts.headers.remove(CONTENT_LENGTH);
            let body = Full::new(messages).with_trailers(async move { trailers.map(Ok) });
            Ok(Response::from_parts(parts, Body::new(body)))
        })
    }
}

async fn collect<B>(body: B) -> Result<(Bytes, Option<HeaderMap>), Status>
where
    B: http_body::Body<Data = Bytes>,
    B::Error: Into<BoxError>,
{
    let collected = body
        .collect()
        .await
        .map_err(|error| Status::internal(format!("reading gRPC body failed: {}", error.into())))?;
    let trailers = collected.trailers().cloned();
    Ok((collected.to_bytes(), trailers))
}

fn map_messages(
    messages: &Bytes,
    mut transform: impl FnMut(&[u8]) -> Result<Vec<u8>, Status>,
) -> Result<Bytes, Status> {
    let mut remaining = messages.clone();
    let mut output = BytesMut::with_capacity(remaining.len());
    while remaining.has_remaining() {
        if remaining.len() < FRAME_HEADER_LEN {
            return Err(Status::internal("truncated gRPC frame"));
        }
        if remaining.get_u8() != UNCOMPRESSED {
            return Err(Status::unimplemented(
                "compressed gRPC messages cannot be sealed",
            ));
        }
        let length = usize::try_from(remaining.get_u32())
            .map_err(|_| Status::internal("oversized gRPC frame"))?;
        if remaining.len() < length {
            return Err(Status::internal("truncated gRPC frame"));
        }
        let transformed = transform(&remaining.split_to(length))?;
        let transformed_length = u32::try_from(transformed.len())
            .map_err(|_| Status::resource_exhausted("sealed gRPC message too large"))?;
        output.put_u8(UNCOMPRESSED);
        output.put_u32(transformed_length);
        output.put_slice(&transformed);
    }
    Ok(output.freeze())
}
