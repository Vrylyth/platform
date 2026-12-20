use platform_config::config;
use std::{fs, path::PathBuf};

use reqwest::Url;

use crate::{ProxmoxClient, ProxmoxError};

config! {
    pub struct ProxmoxConfig {
        url,
        token_id,
        token_secret,
        ca: Option<PathBuf>,
    }
}

impl ProxmoxConfig {
    pub fn client(&self) -> Result<ProxmoxClient, ProxmoxError> {
        let url = Url::parse(&self.url).map_err(|error| ProxmoxError::Config(error.to_string()))?;
        let ca = self
            .ca
            .as_ref()
            .map(|path| {
                fs::read(path).map_err(|source| ProxmoxError::ReadCa {
                    path: path.clone(),
                    source,
                })
            })
            .transpose()?;
        ProxmoxClient::new(&url, &self.token_id, &self.token_secret, ca.as_deref())
    }
}
