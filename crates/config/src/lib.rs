mod constants;
mod error;
mod grpc;
mod shutdown;

pub use error::Error;
pub use grpc::serve;
pub use platform_macros::grpc;
pub use shutdown::shutdown_signal;

use figment::{Figment, providers::Env};
use serde::de::DeserializeOwned;
use tracing_subscriber::{EnvFilter, fmt};

use crate::constants::SECTION_SEPARATOR;

pub fn init<T: DeserializeOwned>() -> Result<T, Box<figment::Error>> {
    let _already_set = fmt()
        .json()
        .with_env_filter(EnvFilter::from_default_env())
        .try_init();
    from_env()
}

pub fn from_env<T: DeserializeOwned>() -> Result<T, Box<figment::Error>> {
    Env::raw()
        .iter()
        .filter_map(|(name, value)| Some((key(name.as_str())?, value)))
        .fold(Figment::new(), |figment, entry| figment.merge(entry))
        .extract_lossy()
        .map_err(Box::new)
}

fn key(name: &str) -> Option<String> {
    let sections: Vec<&str> = name.split(SECTION_SEPARATOR).collect();
    if sections.iter().any(|section| section.is_empty()) {
        return None;
    }
    Some(sections.join(".").to_lowercase())
}

#[macro_export]
macro_rules! config {
    ($(#[$meta:meta])* $vis:vis struct $name:ident { $($field:ident $(: $ty:ty)?),* $(,)? }) => {
        $(#[$meta])*
        #[derive(::serde::Deserialize)]
        $vis struct $name {
            $(pub $field: $crate::config!(@type $($ty)?)),*
        }
    };
    (@type) => { ::std::string::String };
    (@type $ty:ty) => { $ty };
}
