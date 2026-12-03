//! OAuth 2.1 + PKCE contra id.kick.com con callback en loopback.
//!
//! `REDIRECT_URI` tiene que coincidir **exacto** con el registrado en
//! kick.com/settings/developer, incluido el puerto.
//!
//! El `client_secret` no vive en el repo: se inyecta en el build con
//! `KICK_CLIENT_SECRET` (GitHub secret). En un binario distribuido es extraíble,
//! que es el trade-off normal de un public client con PKCE.

use crate::config::{write_bytes_atomic, AppPaths};
use crate::error::{AppError, AppResult};
use base64::Engine;
use rand::RngCore;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::OnceLock;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

pub const CLIENT_ID: &str = "01M8M97V8RBKC4ZGJVAD3HKQ5Z";
pub const REDIRECT_URI: &str = "http://localhost:53412/oauth/kick/callback";
const CALLBACK_PORT: u16 = 53412;
const CALLBACK_PATH: &str = "/oauth/kick/callback";
const AUTHORIZE_URL: &str = "https://id.kick.com/oauth/authorize";
const TOKEN_URL: &str = "https://id.kick.com/oauth/token";
const SCOPE: &str = "user:read chat:write moderation:ban moderation:chat_message:manage channel:read channel:rewards:read";
const LOGIN_TIMEOUT: Duration = Duration::from_secs(600);
const CONNECTION_IDLE_TIMEOUT: Duration = Duration::from_secs(30);
const MAX_REQUEST_BYTES: usize = 8192;
const EXPIRY_MARGIN_SECS: u64 = 60;
const TOKENS_FILENAME: &str = "kick-oauth.json";

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct KickTokens {
    pub access_token: String,
    pub refresh_token: String,
    /// Unix segundos. 0 = desconocido (se refresca ante el primer 401).
    pub expires_at: u64,
    pub scope: String,
    pub token_type: String,
    /// Cuenta que autorizó. Sirve para reconocer sus propios mensajes en el chat.
    pub user_id: u64,
    pub user_name: String,
}

impl KickTokens {
    pub fn is_expired(&self) -> bool {
        self.access_token.is_empty() || self.expires_at <= now_secs() + EXPIRY_MARGIN_SECS
    }
}

#[derive(Debug, Deserialize)]
struct TokenResponse {
    access_token: String,
    #[serde(default)]
    refresh_token: String,
    #[serde(default)]
    expires_in: u64,
    #[serde(default)]
    scope: String,
    #[serde(default)]
    token_type: String,
}

impl TokenResponse {
    fn into_tokens(self, previous_refresh: Option<&str>) -> KickTokens {
        KickTokens {
            access_token: self.access_token,
            refresh_token: match self.refresh_token.is_empty() {
                true => previous_refresh.unwrap_or_default().to_string(),
                false => self.refresh_token,
            },
            expires_at: now_secs().saturating_add(self.expires_in),
            scope: self.scope,
            token_type: self.token_type,
            user_id: 0,
            user_name: String::new(),
        }
    }
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn client_secret() -> AppResult<String> {
    if let Ok(value) = std::env::var("KICK_CLIENT_SECRET") {
        let trimmed = value.trim();
        if !trimmed.is_empty() {
            return Ok(trimmed.to_string());
        }
    }
    option_env!("KICK_CLIENT_SECRET")
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .ok_or_else(|| {
            AppError::Config(String::from(
                "falta KICK_CLIENT_SECRET en el build (agregalo como secret del repo o en el entorno)",
            ))
        })
}

fn b64url(bytes: &[u8]) -> String {
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(bytes)
}

fn random_token(bytes: usize) -> String {
    let mut buf = vec![0u8; bytes];
    rand::thread_rng().fill_bytes(&mut buf);
    b64url(&buf)
}

/// RFC 7636 S256: BASE64URL(SHA256(ASCII(verifier))).
pub fn pkce_challenge(verifier: &str) -> String {
    b64url(&Sha256::digest(verifier.as_bytes()))
}

pub fn authorize_url(state: &str, challenge: &str) -> String {
    let mut ser = url::form_urlencoded::Serializer::new(format!("{AUTHORIZE_URL}?"));
    ser.append_pair("response_type", "code")
        .append_pair("client_id", CLIENT_ID)
        .append_pair("redirect_uri", REDIRECT_URI)
        .append_pair("scope", SCOPE)
        .append_pair("code_challenge", challenge)
        .append_pair("code_challenge_method", "S256")
        .append_pair("state", state);
    ser.finish()
}

/// Extrae el `code` del target HTTP del callback, validando `state`.
pub fn parse_callback(target: &str, expected_state: &str) -> AppResult<String> {
    let query = target.split_once('?').map_or("", |(_, q)| q);
    let mut code = None;
    let mut state = None;
    let mut error = None;
    let mut error_description = None;

    for (key, value) in url::form_urlencoded::parse(query.as_bytes()) {
        match key.as_ref() {
            "code" => code = Some(value.into_owned()),
            "state" => state = Some(value.into_owned()),
            "error" => error = Some(value.into_owned()),
            "error_description" => error_description = Some(value.into_owned()),
            _ => {}
        }
    }

    if let Some(err) = error {
        return Err(AppError::Kick(match error_description {
            Some(desc) => format!("Kick rechazó la autorización: {desc}"),
            None => format!("Kick rechazó la autorización ({err})"),
        }));
    }
    if state.as_deref() != Some(expected_state) {
        return Err(AppError::Kick(String::from(
            "la respuesta de Kick no coincide con el state esperado",
        )));
    }
    code.filter(|c| !c.is_empty())
        .ok_or_else(|| AppError::Kick(String::from("Kick no devolvió el código de autorización")))
}

fn request_target(request: &str) -> AppResult<&str> {
    request
        .lines()
        .next()
        .and_then(|line| line.split_whitespace().nth(1))
        .ok_or_else(|| AppError::Kick(String::from("callback HTTP inválido")))
}

fn tokens_path(paths: &AppPaths) -> std::path::PathBuf {
    paths.root.join(TOKENS_FILENAME)
}

pub fn load_tokens(paths: &AppPaths) -> Option<KickTokens> {
    let raw = std::fs::read_to_string(tokens_path(paths)).ok()?;
    serde_json::from_str::<KickTokens>(&raw).ok()
}

pub fn save_tokens(paths: &AppPaths, tokens: &KickTokens) -> AppResult<()> {
    let json = serde_json::to_string_pretty(tokens)?;
    write_bytes_atomic(&tokens_path(paths), json.as_bytes())
}

pub fn clear_tokens(paths: &AppPaths) {
    let _ = std::fs::remove_file(tokens_path(paths));
}

fn http_client() -> AppResult<reqwest::Client> {
    static CLIENT: OnceLock<reqwest::Client> = OnceLock::new();
    if let Some(client) = CLIENT.get() {
        return Ok(client.clone());
    }
    let client = reqwest::Client::builder()
        .use_native_tls()
        .timeout(Duration::from_secs(20))
        .build()
        .map_err(AppError::from)?;
    Ok(CLIENT.get_or_init(|| client).clone())
}

async fn post_token(body: String) -> AppResult<TokenResponse> {
    let resp = http_client()?
        .post(TOKEN_URL)
        .header(reqwest::header::CONTENT_TYPE, "application/x-www-form-urlencoded")
        .body(body)
        .send()
        .await?;
    let status = resp.status();
    let text = resp.text().await?;
    if !status.is_success() {
        return Err(AppError::Kick(format!(
            "Kick rechazó el token ({status}): {}",
            text.chars().take(200).collect::<String>()
        )));
    }
    serde_json::from_str::<TokenResponse>(&text)
        .map_err(|err| AppError::Kick(format!("respuesta de token inválida: {err}")))
}

pub async fn exchange_code(code: &str, verifier: &str) -> AppResult<KickTokens> {
    let secret = client_secret()?;
    let body = url::form_urlencoded::Serializer::new(String::new())
        .append_pair("grant_type", "authorization_code")
        .append_pair("client_id", CLIENT_ID)
        .append_pair("client_secret", &secret)
        .append_pair("redirect_uri", REDIRECT_URI)
        .append_pair("code_verifier", verifier)
        .append_pair("code", code)
        .finish();
    let tokens = post_token(body).await?.into_tokens(None);
    if tokens.access_token.is_empty() {
        return Err(AppError::Kick(String::from("Kick devolvió un token vacío")));
    }
    Ok(tokens)
}

pub async fn refresh(tokens: &KickTokens) -> AppResult<KickTokens> {
    if tokens.refresh_token.is_empty() {
        return Err(AppError::Kick(String::from("no hay refresh token para renovar")));
    }
    let secret = client_secret()?;
    let body = url::form_urlencoded::Serializer::new(String::new())
        .append_pair("grant_type", "refresh_token")
        .append_pair("client_id", CLIENT_ID)
        .append_pair("client_secret", &secret)
        .append_pair("refresh_token", &tokens.refresh_token)
        .finish();
    let mut refreshed = post_token(body)
        .await?
        .into_tokens(Some(&tokens.refresh_token));
    // El refresh no devuelve la cuenta: conservar la identidad ya autorizada.
    refreshed.user_id = tokens.user_id;
    refreshed.user_name = tokens.user_name.clone();
    if refreshed.access_token.is_empty() {
        return Err(AppError::Kick(String::from("Kick devolvió un token vacío")));
    }
    Ok(refreshed)
}

/// Deja el puerto del callback reservado antes de abrir el navegador, para no
/// perder la respuesta. Escucha en IPv4 e IPv6: `localhost` puede resolver a ::1.
pub struct CallbackListener {
    v4: Option<TcpListener>,
    v6: Option<TcpListener>,
}

impl CallbackListener {
    pub async fn bind() -> AppResult<Self> {
        let v4 = TcpListener::bind(("127.0.0.1", CALLBACK_PORT)).await.ok();
        let v6 = TcpListener::bind(("::1", CALLBACK_PORT)).await.ok();
        if v4.is_none() && v6.is_none() {
            return Err(AppError::Kick(format!(
                "el puerto {CALLBACK_PORT} está ocupado; cerralo y reintentá el login"
            )));
        }
        Ok(Self { v4, v6 })
    }

    async fn accept(&self) -> AppResult<TcpStream> {
        match (&self.v4, &self.v6) {
            (Some(a), Some(b)) => tokio::select! {
                r = a.accept() => r,
                r = b.accept() => r,
            },
            (Some(a), None) => a.accept().await,
            (None, Some(b)) => b.accept().await,
            (None, None) => return Err(AppError::Kick(String::from("callback listener cerrado"))),
        }
        .map(|(stream, _)| stream)
        .map_err(|err| AppError::Kick(format!("callback listener: {err}")))
    }
}

async fn read_request(stream: &mut TcpStream) -> AppResult<String> {
    let mut buf = Vec::with_capacity(1024);
    let mut chunk = [0u8; 1024];
    loop {
        let read = stream.read(&mut chunk).await?;
        if read == 0 {
            break;
        }
        buf.extend_from_slice(&chunk[..read]);
        if buf.windows(4).any(|w| w == b"\r\n\r\n") || buf.len() >= MAX_REQUEST_BYTES {
            break;
        }
    }
    Ok(String::from_utf8_lossy(&buf).into_owned())
}

async fn write_http(stream: &mut TcpStream, status: &str, body: &str) {
    let response = format!(
        "HTTP/1.1 {status}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    let _ = stream.write_all(response.as_bytes()).await;
    let _ = stream.flush().await;
}

async fn write_response(stream: &mut TcpStream, ok: bool) {
    let message = if ok {
        "Listo. Podés cerrar esta pestaña y volver a KickFlip."
    } else {
        "No se pudo completar la autorización. Mirá el mensaje en KickFlip."
    };
    let body = format!(
        "<!doctype html><meta charset=utf-8><title>KickFlip</title>\
<body style=\"font-family:system-ui;background:#0b0e0f;color:#e6e6e6;display:grid;place-items:center;height:100vh;margin:0\">\
<p>{message}</p>"
    );
    write_http(stream, "200 OK", &body).await;
}

/// Solo el path del callback cuenta. Un `starts_with` a secas aceptaría
/// `/oauth/kick/callbackXYZ`.
fn is_callback_target(target: &str) -> bool {
    match target.strip_prefix(CALLBACK_PATH) {
        Some(rest) => rest.is_empty() || rest.starts_with('?'),
        None => false,
    }
}

fn timeout_error() -> AppError {
    AppError::Kick(String::from("timeout esperando la autorización de Kick"))
}

async fn handle_callback_connection(
    mut stream: TcpStream,
    expected_state: String,
) -> Option<AppResult<String>> {
    let request = match tokio::time::timeout(CONNECTION_IDLE_TIMEOUT, read_request(&mut stream)).await {
        Ok(Ok(request)) => request,
        _ => return None,
    };
    let Ok(target) = request_target(&request) else {
        return None;
    };
    if !is_callback_target(target) {
        write_http(&mut stream, "404 Not Found", "not found").await;
        return None;
    }
    let parsed = parse_callback(target, &expected_state);
    write_response(&mut stream, parsed.is_ok()).await;
    Some(parsed)
}

/// Espera el callback en un listener ya reservado y devuelve el `code`.
///
/// Cada conexión se atiende en su propia tarea: el navegador abre sockets de
/// preconnect vacíos y, si se leen en serie, bloquean la redirección real.
pub async fn await_code(listener: &CallbackListener, expected_state: &str) -> AppResult<String> {
    let deadline = tokio::time::Instant::now() + LOGIN_TIMEOUT;
    let (tx, mut rx) = tokio::sync::mpsc::channel::<AppResult<String>>(8);

    loop {
        let remaining = deadline.saturating_duration_since(tokio::time::Instant::now());
        if remaining.is_zero() {
            return Err(timeout_error());
        }

        tokio::select! {
            accepted = tokio::time::timeout(remaining, listener.accept()) => {
                match accepted {
                    Ok(Ok(stream)) => {
                        let tx = tx.clone();
                        let state = expected_state.to_string();
                        tokio::spawn(async move {
                            if let Some(result) = handle_callback_connection(stream, state).await {
                                let _ = tx.send(result).await;
                            }
                        });
                    }
                    Ok(Err(err)) => return Err(err),
                    Err(_) => return Err(timeout_error()),
                }
            }
            result = rx.recv() => {
                if let Some(result) = result {
                    return result;
                }
            }
        }
    }
}

static LOGIN_IN_PROGRESS: AtomicBool = AtomicBool::new(false);

/// Un solo login a la vez. Sin esto, un segundo intento choca con el puerto del
/// callback que tomó el primero y el error resultante ("puerto ocupado") miente.
struct LoginGuard;

impl LoginGuard {
    fn acquire() -> AppResult<Self> {
        LOGIN_IN_PROGRESS
            .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
            .map(|_| Self)
            .map_err(|_| AppError::Kick(String::from("ya hay una autorización de Kick en curso")))
    }
}

impl Drop for LoginGuard {
    fn drop(&mut self) {
        LOGIN_IN_PROGRESS.store(false, Ordering::SeqCst);
    }
}

/// Flujo completo: reserva el puerto, abre el navegador, espera y canjea el código.
pub async fn login(app: &tauri::AppHandle, paths: &AppPaths) -> AppResult<KickTokens> {
    use tauri_plugin_opener::OpenerExt;

    let _login_guard = LoginGuard::acquire()?;

    let listener = CallbackListener::bind().await?;
    let verifier = random_token(32);
    let state = random_token(16);
    let url = authorize_url(&state, &pkce_challenge(&verifier));

    app.opener()
        .open_url(url, None::<&str>)
        .map_err(|err| AppError::Window(format!("no se pudo abrir el navegador: {err}")))?;

    let code = await_code(&listener, &state).await?;
    let mut tokens = exchange_code(&code, &verifier).await?;
    // Best-effort: si falla, el login igual sirve y el reconocimiento cae al texto.
    if let Ok((user_id, user_name)) = crate::kick::official::authorized_user(&tokens.access_token).await
    {
        tokens.user_id = user_id;
        tokens.user_name = user_name;
    }
    save_tokens(paths, &tokens)?;
    Ok(tokens)
}

/// Devuelve un access token vigente, renovándolo si está por vencer.
///
/// Un solo refresh a la vez: Kick rota el `refresh_token` y dos pedidos
/// concurrentes con el mismo token hacen fallar al segundo con `invalid_grant`.
pub async fn valid_access_token(paths: &AppPaths) -> AppResult<String> {
    let tokens = load_tokens(paths)
        .ok_or_else(|| AppError::Kick(String::from("no hay sesión de Kick autorizada")))?;
    if !tokens.is_expired() {
        return Ok(tokens.access_token);
    }

    static REFRESH_LOCK: OnceLock<tokio::sync::Mutex<()>> = OnceLock::new();
    let _guard = REFRESH_LOCK
        .get_or_init(|| tokio::sync::Mutex::new(()))
        .lock()
        .await;

    // Otro pedido pudo haber renovado mientras esperábamos el turno.
    let tokens = load_tokens(paths)
        .ok_or_else(|| AppError::Kick(String::from("no hay sesión de Kick autorizada")))?;
    if !tokens.is_expired() {
        return Ok(tokens.access_token);
    }

    let refreshed = refresh(&tokens).await?;
    save_tokens(paths, &refreshed)?;
    Ok(refreshed.access_token)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pkce_challenge_matches_rfc7636_vector() {
        // Vector publicado en el RFC 7636, Apéndice B.
        assert_eq!(
            pkce_challenge("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk"),
            "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"
        );
    }

    #[test]
    fn authorize_url_carries_every_required_parameter() {
        let url = authorize_url("st4te", "ch4llenge");
        assert!(url.starts_with("https://id.kick.com/oauth/authorize?"));
        assert!(url.contains("response_type=code"));
        assert!(url.contains("code_challenge_method=S256"));
        assert!(url.contains("challenge=ch4llenge"));
        assert!(url.contains("state=st4te"));
        assert!(url.contains("redirect_uri=http%3A%2F%2Flocalhost%3A53412%2Foauth%2Fkick%2Fcallback"));
    }

    #[test]
    fn parse_callback_returns_code_when_state_matches() {
        let target = "/oauth/kick/callback?code=abc123&state=xyz";
        assert_eq!(parse_callback(target, "xyz").unwrap(), "abc123");
    }

    #[test]
    fn parse_callback_rejects_foreign_state() {
        let target = "/oauth/kick/callback?code=abc123&state=attacker";
        assert!(parse_callback(target, "xyz").is_err());
    }

    #[test]
    fn parse_callback_surfaces_authorization_errors() {
        let target = "/oauth/kick/callback?error=access_denied&error_description=user+denied";
        let err = parse_callback(target, "xyz").unwrap_err().to_string();
        assert!(err.contains("user denied"), "mensaje inesperado: {err}");
    }

    #[test]
    fn parse_callback_needs_a_code() {
        assert!(parse_callback("/oauth/kick/callback?state=xyz", "xyz").is_err());
        assert!(parse_callback("/oauth/kick/callback?code=&state=xyz", "xyz").is_err());
    }

    #[test]
    fn only_one_login_can_be_in_flight() {
        let first = LoginGuard::acquire().expect("primer login");
        assert!(LoginGuard::acquire().is_err());
        drop(first);
        assert!(LoginGuard::acquire().is_ok());
    }

    #[test]
    fn only_the_callback_path_is_answered() {
        assert!(is_callback_target("/oauth/kick/callback"));
        assert!(is_callback_target("/oauth/kick/callback?code=a&state=b"));
        assert!(!is_callback_target("/oauth/kick/callbackXYZ"));
        assert!(!is_callback_target("/favicon.ico"));
        assert!(!is_callback_target("/"));
    }

    #[test]
    fn request_target_reads_the_first_line_path() {
        let raw = "GET /oauth/kick/callback?code=a&state=b HTTP/1.1\r\nHost: localhost\r\n\r\n";
        assert_eq!(request_target(raw).unwrap(), "/oauth/kick/callback?code=a&state=b");
        assert!(request_target("").is_err());
    }

    #[test]
    fn tokens_round_trip_and_expiry_respect_the_margin() {
        let dir = tempfile::tempdir().unwrap();
        let paths = AppPaths::from_root(dir.path()).unwrap();

        assert!(load_tokens(&paths).is_none());

        let live = KickTokens {
            access_token: String::from("tok"),
            refresh_token: String::from("ref"),
            expires_at: now_secs() + 3600,
            scope: String::from("chat:write"),
            token_type: String::from("bearer"),
            user_id: 42,
            user_name: String::from("streamer"),
        };
        save_tokens(&paths, &live).unwrap();
        let loaded = load_tokens(&paths).unwrap();
        assert_eq!(loaded.access_token, "tok");
        assert_eq!(loaded.refresh_token, "ref");
        assert_eq!(loaded.user_name, "streamer");
        assert!(!loaded.is_expired());

        let stale = KickTokens {
            expires_at: now_secs() + EXPIRY_MARGIN_SECS / 2,
            ..live
        };
        assert!(stale.is_expired());

        clear_tokens(&paths);
        assert!(load_tokens(&paths).is_none());
    }
}
