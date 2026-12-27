mod config;

use anyhow::{Context, Result};
use platform_config::{init, shutdown_signal};
use platform_relay::Relay;
use tokio::select;
use tracing::info;

use crate::config::Config;

#[tokio::main]
async fn main() -> Result<()> {
    let config: Config = init().context("reading configuration")?;

    let relay = Relay::connect(
        &config.tls.redis(&config.redis_url)?,
        config.tls.kafka(config.kafka_brokers()).await?,
        config.consumer_name.clone(),
        config.kafka_replication_factor,
    )
    .await
    .context("connecting to Redis")?;

    info!(consumer = %config.consumer_name, "outbox relay started");
    select! {
        result = relay.run() => result?,
        () = shutdown_signal() => info!("outbox relay stopping"),
    }
    Ok(())
}
