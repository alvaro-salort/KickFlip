//! Cliente de la API pública de Kick (`api.kick.com/public/v1`).
//!
//! Solo cubre las operaciones cuya forma es inequívoca: enviar y borrar
//! mensajes. Ban/timeout queda en la webview porque el endpoint oficial exige
//! `user_id` numérico y no existe endpoint usuario→id.

use crate::error::{AppError, AppResult};
use serde_json::json;
use std::sync::OnceLock;
use std::time::Duration;

const API_BASE: &str = "https://api.kick.com/public/v1";
const TIMEOUT: Duration = Duration::from_secs(15);
const MAX_CONTENT_CHARS: usize = 500;

fn client() -> AppResult<reqwest::Client> {
    static CLIENT: OnceLock<reqwest::Client> = OnceLock::new();
    if let Some(client) = CLIENT.get() {
        return Ok(client.clone());
    }
    let client = reqwest::Client::builder()
        .use_native_tls()
        .timeout(TIMEOUT)
        .user_agent(concat!("KickFlip/", env!("CARGO_PKG_VERSION")))
        .build()
        .map_err(AppError::from)?;
    Ok(CLIENT.get_or_init(|| client).clone())
}

async fn expect_success(request: reqwest::RequestBuilder) -> AppResult<()> {
    let resp = request.send().await?;
    let status = resp.status();
    if status.is_success() {
        return Ok(());
    }
    let body = resp.text().await.unwrap_or_default();
    Err(match status.as_u16() {
        401 => AppError::KickAuth(String::from(super::oauth::SESSION_EXPIRED_MSG)),
        403 => AppError::Kick(String::from(
            "tu cuenta de Kick no tiene permiso para eso en este canal. Si conectaste otra cuenta, volvé a conectar con la del canal.",
        )),
        429 => AppError::Kick(String::from(
            "Kick está limitando los pedidos (429). Esperá unos segundos.",
        )),
        _ => {
            tracing::warn!(%status, body = %body.chars().take(200).collect::<String>(), "la API de Kick rechazó el pedido");
            AppError::Kick(format!(
                "Kick no aceptó el pedido ({}). Probá de nuevo en unos segundos.",
                status.as_u16()
            ))
        }
    })
}

/// Un id de mensaje de Kick es alfanumérico con guiones. Rechazar el resto evita
/// inyectar segmentos en la URL.
fn validate_message_id(id: &str) -> AppResult<&str> {
    let clean = id.trim();
    if clean.is_empty()
        || !clean
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        return Err(AppError::InvalidInput(String::from("id de mensaje inválido")));
    }
    Ok(clean)
}

/// Kick corta en 500 caracteres percibidos; truncar es mejor que un 400.
fn clamp_content(content: &str) -> String {
    content.chars().take(MAX_CONTENT_CHARS).collect()
}

pub async fn send_chat(token: &str, broadcaster_id: u64, content: &str) -> AppResult<()> {
    let text = clamp_content(content);
    if text.trim().is_empty() {
        return Err(AppError::InvalidInput(String::from("mensaje vacío")));
    }
    let body = json!({
        "content": text,
        "type": "user",
        "broadcaster_user_id": broadcaster_id,
    });
    expect_success(
        client()?
            .post(format!("{API_BASE}/chat"))
            .bearer_auth(token)
            .json(&body),
    )
    .await
}

pub async fn delete_message(token: &str, message_id: &str) -> AppResult<()> {
    let id = validate_message_id(message_id)?;
    expect_success(
        client()?
            .delete(format!("{API_BASE}/chat/{id}"))
            .bearer_auth(token),
    )
    .await
}

/// Cuenta dueña del token. Sin parámetros, `/users` devuelve la autorizada.
pub async fn authorized_user(token: &str) -> AppResult<(u64, String)> {
    let resp = client()?
        .get(format!("{API_BASE}/users"))
        .bearer_auth(token)
        .send()
        .await?;
    let status = resp.status();
    if !status.is_success() {
        return Err(AppError::Kick(format!(
            "no se pudo leer la cuenta autorizada ({status})"
        )));
    }
    let body: serde_json::Value = resp.json().await?;
    let first = body
        .get("data")
        .and_then(|data| data.as_array())
        .and_then(|rows| rows.first());
    let user_id = first
        .and_then(|row| row.get("user_id"))
        .and_then(serde_json::Value::as_u64)
        .unwrap_or(0);
    let user_name = first
        .and_then(|row| row.get("name"))
        .and_then(serde_json::Value::as_str)
        .unwrap_or_default()
        .to_string();
    Ok((user_id, user_name))
}

/// Slug del canal de la cuenta autorizada. Con esto el login alcanza para
/// conectar: el streamer no tiene que escribir el nombre del canal.
pub async fn channel_slug_for(token: &str, broadcaster_user_id: u64) -> AppResult<String> {
    let mut url = format!("{API_BASE}/channels");
    if broadcaster_user_id != 0 {
        url.push_str(&format!("?broadcaster_user_id={broadcaster_user_id}"));
    }
    let resp = client()?.get(url).bearer_auth(token).send().await?;
    let status = resp.status();
    if !status.is_success() {
        return Err(AppError::Kick(format!(
            "no se pudo leer el canal de la cuenta ({status})"
        )));
    }
    let body: serde_json::Value = resp.json().await?;
    parse_channel_slug(&body).ok_or_else(|| {
        AppError::Kick(String::from(
            "Kick no devolvió un canal para esta cuenta. Revisá que tenga el email verificado y el nombre de usuario elegido.",
        ))
    })
}

fn parse_channel_slug(body: &serde_json::Value) -> Option<String> {
    body.get("data")?
        .as_array()?
        .first()?
        .get("slug")?
        .as_str()
        .map(str::trim)
        .filter(|slug| !slug.is_empty())
        .map(str::to_string)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn message_ids_with_path_characters_are_rejected() {
        assert!(validate_message_id("01J8Z4K9XQ").is_ok());
        assert!(validate_message_id("a-b_c").is_ok());
        assert!(validate_message_id("").is_err());
        assert!(validate_message_id("../token").is_err());
        assert!(validate_message_id("abc/def").is_err());
        assert!(validate_message_id("abc?x=1").is_err());
    }

    #[test]
    fn channel_slug_is_read_from_the_public_api() {
        let body = json!({ "data": [{ "broadcaster_user_id": 7, "slug": "tomas-kj4" }] });
        assert_eq!(parse_channel_slug(&body).as_deref(), Some("tomas-kj4"));
        assert_eq!(parse_channel_slug(&json!({ "data": [] })), None);
        assert_eq!(parse_channel_slug(&json!({ "data": [{ "slug": " " }] })), None);
    }

    #[test]
    fn content_is_clamped_to_the_api_limit() {
        let long = "á".repeat(MAX_CONTENT_CHARS + 50);
        let clamped = clamp_content(&long);
        assert_eq!(clamped.chars().count(), MAX_CONTENT_CHARS);
        // Cortar por chars no parte un carácter multibyte.
        assert!(clamped.chars().all(|c| c == 'á'));
        assert_eq!(clamp_content("hola"), "hola");
    }
}
