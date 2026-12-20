use std::path::PathBuf;

use reqwest::StatusCode;

#[derive(Debug, thiserror::Error)]
pub enum ProxmoxError {
    #[error("cannot read Proxmox CA {path}")]
    ReadCa {
        path: PathBuf,
        source: std::io::Error,
    },
    #[error("invalid Proxmox configuration: {0}")]
    Config(String),
    #[error("Proxmox request failed")]
    Request(#[from] reqwest::Error),
    #[error("endpoint path {0} leaves its own route")]
    Path(String),
    #[error("Proxmox answered {0}")]
    Status(StatusCode),
}
