use http::{Request, Response};
use std::{convert::Infallible, future::Future};
use tower::Service;

use platform_security::{GrpcSeal, PayloadCipher, Tls};
use tokio::net::TcpListener;
use tokio_stream::wrappers::TcpListenerStream;
use tonic::{
    body::Body,
    server::NamedService,
    transport::{Error, Server},
};

pub async fn serve<S>(
    listener: TcpListener,
    service: S,
    tls: &Tls,
    cipher: &PayloadCipher,
    shutdown: impl Future<Output = ()>,
) -> Result<(), Error>
where
    S: Service<Request<Body>, Response = Response<Body>, Error = Infallible>
        + NamedService
        + Clone
        + Send
        + Sync
        + 'static,
    S::Future: Send + 'static,
{
    Server::builder()
        .tls_config(tls.grpc_server())?
        .layer(GrpcSeal::server(cipher.clone()))
        .add_service(service)
        .serve_with_incoming_shutdown(TcpListenerStream::new(listener), shutdown)
        .await
}
