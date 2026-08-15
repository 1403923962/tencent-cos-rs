//! Error types for the COS client.

use thiserror::Error;

#[derive(Debug, Error)]
pub enum CosError {
    #[error("http error: {0}")]
    Http(#[from] reqwest::Error),

    #[error("cos error {status}: {body}")]
    Cos { status: reqwest::StatusCode, body: String },

    #[error("missing config: {0}")]
    Config(String),

    #[error("invalid response: {0}")]
    Response(String),
}

pub type Result<T> = std::result::Result<T, CosError>;
