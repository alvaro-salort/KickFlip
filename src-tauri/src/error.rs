use thiserror::Error;

/// Domain error type propagated across backend modules and mapped to IPC strings.
#[derive(Debug, Error)]
pub enum AppError {
    #[error("invalid input: {0}")]
    InvalidInput(String),

    #[error("configuration error: {0}")]
    Config(String),

    #[error("io failure: {0}")]
    Io(#[from] std::io::Error),

    #[error("serialization failure: {0}")]
    Serialization(#[from] serde_json::Error),

    #[error("network request failed: {0}")]
    Network(#[from] reqwest::Error),

    #[error("websocket error: {0}")]
    WebSocket(String),

    #[error("kick connection error: {0}")]
    Kick(String),

    #[error("tts synthesis error: {0}")]
    Tts(String),

    #[error("music resolver error: {0}")]
    Music(String),

    #[error("window error: {0}")]
    Window(String),
}

impl From<AppError> for String {
    fn from(err: AppError) -> Self {
        err.to_string()
    }
}

pub type AppResult<T> = Result<T, AppError>;
