use std::{io, net::SocketAddr};

use axum::Router;
use axum_server::{Handle, bind_rustls, tls_rustls::RustlsConfig};
use platform_security::Tls;
use tokio::spawn;

use crate::{constants::SHUTDOWN_GRACE, shutdown_signal};

pub async fn serve_https(addr: SocketAddr, app: Router, tls: Tls) -> io::Result<()> {
    let https = RustlsConfig::from_pem(tls.cert, tls.key).await?;
    let handle = Handle::new();
    let stop = handle.clone();
    spawn(async move {
        shutdown_signal().await;
        stop.graceful_shutdown(Some(SHUTDOWN_GRACE));
    });
    bind_rustls(addr, https)
        .handle(handle)
        .serve(app.into_make_service())
        .await
}
