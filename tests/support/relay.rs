use std::net::{Ipv4Addr, TcpListener};
use tokio::spawn;

use platform_relay::Relay;
use platform_security::{Tls, init_crypto};
use redis::aio::ConnectionManager;
use rskafka::{
    client::{Client, partition::UnknownTopicHandling},
    record::Record,
};
use testcontainers::{
    ContainerAsync, GenericImage, ImageExt,
    core::{IntoContainerPort, WaitFor},
    runners::AsyncRunner,
};

use super::{REDIS_PORT, issue_tls, start_redis};

const KAFKA_PORT: u16 = 9093;
const MAX_FETCH_BYTES: i32 = 1024 * 1024;
const FETCH_WAIT_MS: i32 = 500;

pub struct RelayStack {
    pub redis: ConnectionManager,
    kafka: Client,
    _redis_container: ContainerAsync<GenericImage>,
    _kafka_container: ContainerAsync<GenericImage>,
}

impl RelayStack {
    pub async fn start() -> Self {
        init_crypto();
        let tls = issue_tls();
        let kafka_port = free_port();
        let redis_container = start_redis(&tls).await;
        let kafka_container = start_kafka(&tls, kafka_port).await;
        let redis_port = redis_container
            .get_host_port_ipv4(REDIS_PORT)
            .await
            .unwrap();
        let redis_client = tls
            .redis(&format!("rediss://127.0.0.1:{redis_port}"))
            .unwrap();
        let brokers = vec![format!("127.0.0.1:{kafka_port}")];
        let relay = Relay::connect(
            &redis_client,
            tls.kafka(brokers.clone()).await.unwrap(),
            "relay-test".to_owned(),
            1,
        )
        .await
        .unwrap();
        spawn(relay.run());

        Self {
            redis: redis_client.get_connection_manager().await.unwrap(),
            kafka: tls.kafka(brokers).await.unwrap(),
            _redis_container: redis_container,
            _kafka_container: kafka_container,
        }
    }

    pub async fn published(&self, topic: &str, count: usize) -> Vec<Record> {
        let partition = self
            .kafka
            .partition_client(topic, 0, UnknownTopicHandling::Retry)
            .await
            .unwrap();
        let mut records = Vec::new();
        while records.len() < count {
            let offset = i64::try_from(records.len()).unwrap();
            let (fetched, _) = partition
                .fetch_records(offset, 1..MAX_FETCH_BYTES, FETCH_WAIT_MS)
                .await
                .unwrap();
            records.extend(fetched.into_iter().map(|fetched| fetched.record));
        }
        records
    }
}

fn free_port() -> u16 {
    TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
        .unwrap()
        .local_addr()
        .unwrap()
        .port()
}

async fn start_kafka(tls: &Tls, port: u16) -> ContainerAsync<GenericImage> {
    let keystore = [tls.key.as_slice(), tls.cert.as_slice()].concat();
    GenericImage::new("apache/kafka", "4.1.0")
        .with_wait_for(WaitFor::message_on_stdout("Kafka Server started"))
        .with_mapped_port(port, KAFKA_PORT.tcp())
        .with_copy_to("/tls/ca.crt", tls.ca.clone())
        .with_copy_to("/tls/keystore.pem", keystore)
        .with_env_var("KAFKA_NODE_ID", "1")
        .with_env_var("KAFKA_PROCESS_ROLES", "broker,controller")
        .with_env_var("KAFKA_LISTENERS", "BROKER://:9093,CONTROLLER://:9094")
        .with_env_var(
            "KAFKA_ADVERTISED_LISTENERS",
            format!("BROKER://127.0.0.1:{port}"),
        )
        .with_env_var(
            "KAFKA_LISTENER_SECURITY_PROTOCOL_MAP",
            "BROKER:SSL,CONTROLLER:PLAINTEXT",
        )
        .with_env_var("KAFKA_INTER_BROKER_LISTENER_NAME", "BROKER")
        .with_env_var("KAFKA_CONTROLLER_LISTENER_NAMES", "CONTROLLER")
        .with_env_var("KAFKA_CONTROLLER_QUORUM_VOTERS", "1@localhost:9094")
        .with_env_var("KAFKA_SSL_KEYSTORE_TYPE", "PEM")
        .with_env_var("KAFKA_SSL_KEYSTORE_LOCATION", "/tls/keystore.pem")
        .with_env_var("KAFKA_SSL_TRUSTSTORE_TYPE", "PEM")
        .with_env_var("KAFKA_SSL_TRUSTSTORE_LOCATION", "/tls/ca.crt")
        .with_env_var("KAFKA_SSL_CLIENT_AUTH", "required")
        .with_env_var("KAFKA_AUTO_CREATE_TOPICS_ENABLE", "false")
        .with_env_var("KAFKA_OFFSETS_TOPIC_REPLICATION_FACTOR", "1")
        .start()
        .await
        .unwrap()
}
