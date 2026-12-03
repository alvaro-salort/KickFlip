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

    /// Kick rechazó el token o el refresh: hay que volver a autorizar la cuenta.
    #[error("kick auth rejected: {0}")]
    KickAuth(String),

    #[error("tts synthesis error: {0}")]
    Tts(String),

    #[error("music resolver error: {0}")]
    Music(String),

    #[error("window error: {0}")]
    Window(String),
}

impl AppError {
    /// Texto para mostrar en la app. El `Display` queda para los logs: lleva el
    /// prefijo técnico en inglés, que al streamer no le dice nada.
    pub fn user_message(&self) -> String {
        match self {
            Self::InvalidInput(msg)
            | Self::Config(msg)
            | Self::Kick(msg)
            | Self::KickAuth(msg)
            | Self::Tts(msg)
            | Self::Music(msg) => capitalize(msg),
            Self::Network(err) if err.is_timeout() => String::from(
                "Kick tardó demasiado en responder. Revisá tu conexión y probá de nuevo.",
            ),
            Self::Network(err) if err.is_connect() => String::from(
                "No hay conexión con Kick. Revisá tu internet o el antivirus/firewall.",
            ),
            Self::Network(_) => String::from(
                "Falló la conexión con Kick. Probá de nuevo en unos segundos.",
            ),
            Self::WebSocket(_) => String::from("Se cortó la conexión en vivo con Kick."),
            Self::Window(msg) => format!("No se pudo abrir una ventana: {msg}"),
            Self::Io(err) => format!("No se pudo leer o escribir un archivo: {err}"),
            Self::Serialization(_) => String::from("Un archivo de datos está dañado o es inválido."),
        }
    }
}

fn capitalize(msg: &str) -> String {
    let mut chars = msg.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

impl From<AppError> for String {
    fn from(err: AppError) -> Self {
        tracing::debug!(error = %err, "error devuelto a la interfaz");
        err.user_message()
    }
}

pub type AppResult<T> = Result<T, AppError>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn user_messages_drop_the_technical_prefix() {
        let err = AppError::Kick(String::from("no se encontró el canal @x en Kick."));
        assert_eq!(String::from(err), "No se encontró el canal @x en Kick.");
        let err = AppError::KickAuth(String::from("tu sesión venció"));
        assert_eq!(err.user_message(), "Tu sesión venció");
    }
}
