use std::future::pending;

use tokio::signal::ctrl_c;
use tracing::error;

pub async fn shutdown_signal() {
    if let Err(error) = ctrl_c().await {
        error!(%error, "cannot listen for Ctrl-C, graceful shutdown is off");
        pending::<()>().await;
    }
}
