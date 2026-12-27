use platform_config::config;
use platform_security::Tls;

config! {
    pub struct Config {
        redis_url,
        kafka_brokers,
        kafka_replication_factor: i16,
        consumer_name,
        tls: Tls,
    }
}

impl Config {
    pub fn kafka_brokers(&self) -> Vec<String> {
        self.kafka_brokers
            .split(',')
            .map(str::trim)
            .filter(|broker| !broker.is_empty())
            .map(str::to_owned)
            .collect()
    }
}
