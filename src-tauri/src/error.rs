use serde::Serialize;
use thiserror::Error;

#[derive(Debug, Error, Clone, Serialize)]
#[serde(tag = "kind", content = "message", rename_all = "camelCase")]
pub enum AppError {
    #[error("Invalid configuration: {0}")]
    Validation(String),

    #[error("Invalid timer transition: {0}")]
    InvalidTransition(String),

    #[error("Profile not found: {0}")]
    NotFound(String),

    #[error("Audio error: {0}")]
    Audio(String),

    #[error("Persistence error: {0}")]
    Persistence(String),

    #[error("Platform integration error: {0}")]
    Platform(String),
}

impl From<std::io::Error> for AppError {
    fn from(err: std::io::Error) -> Self {
        Self::Persistence(err.to_string())
    }
}

impl From<serde_json::Error> for AppError {
    fn from(err: serde_json::Error) -> Self {
        Self::Persistence(err.to_string())
    }
}

pub type AppResult<T> = Result<T, AppError>;
