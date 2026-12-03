pub mod oauth;
pub mod official;
pub mod parser;
pub mod realtime;

use crate::config::{sanitize_channel_slug, AppPaths};
use crate::error::{AppError, AppResult};
use crate::events::{ChatUser, ConnectionState, EventKind, KickEvent, KickStatusSnapshot};
use chrono::{DateTime, Utc};
use realtime::{spawn_realtime_listener, RealtimeConfig, RealtimeHandle};
use serde::Deserialize;
use serde_json::Value;
use std::collections::{HashMap, VecDeque};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, WebviewUrl, WebviewWindowBuilder};
use tokio::sync::{mpsc, oneshot, Mutex, RwLock};
use tokio::task::JoinHandle;

const RESOLVE_TIMEOUT_SECS: u64 = 18;
const POLL_INTERVAL_SECS: u64 = 15;

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ResolvedChannel {
    pub slug: String,
    pub channel_id: u64,
    pub chatroom_id: u64,
    pub broadcaster_user_id: u64,
    pub is_live: bool,
    pub viewers: u64,
    pub followers: u64,
    pub title: String,
    pub category: String,
    pub started_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Copy, Default)]
struct UserRoleFlags {
    follower: bool,
    subscriber: bool,
    moderator: bool,
}

#[derive(Default)]
pub struct PendingBridgeCalls {
    waiters: Mutex<HashMap<String, oneshot::Sender<Result<Value, String>>>>,
}

impl PendingBridgeCalls {
    pub async fn register(&self) -> (String, oneshot::Receiver<Result<Value, String>>) {
        let id = uuid::Uuid::new_v4().to_string();
        let (tx, rx) = oneshot::channel();
        self.waiters.lock().await.insert(id.clone(), tx);
        (id, rx)
    }

    pub async fn resolve(&self, id: &str, payload: Result<Value, String>) {
        if let Some(tx) = self.waiters.lock().await.remove(id) {
            let _ = tx.send(payload);
        }
    }

    pub async fn remove(&self, id: &str) {
        self.waiters.lock().await.remove(id);
    }
}

pub struct KickClient {
    http: reqwest::Client,
    paths: AppPaths,
    status: Arc<RwLock<KickStatusSnapshot>>,
    connect_lock: Mutex<()>,
    recent_sent: Mutex<VecDeque<(String, Instant)>>,
    user_roles: Mutex<HashMap<String, (Instant, UserRoleFlags)>>,
    realtime: Mutex<Option<RealtimeHandle>>,
    poll_task: Mutex<Option<JoinHandle<()>>>,
    state_forward_task: Mutex<Option<JoinHandle<()>>>,
    pub pending_calls: Arc<PendingBridgeCalls>,
}

impl KickClient {
    pub fn new(paths: AppPaths) -> Self {
        let http = reqwest::Client::builder()
            .use_native_tls()
            .user_agent("Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/134.0.0.0 Safari/537.36")
            .timeout(std::time::Duration::from_secs(12))
            .build()
            .unwrap_or_default();

        let tokens = oauth::load_tokens(&paths);
        let own_username = tokens
            .as_ref()
            .map(|tokens| tokens.user_name.clone())
            .unwrap_or_default();
        let initial_status = KickStatusSnapshot {
            oauth_connected: tokens.is_some(),
            oauth_username: own_username,
            ..Default::default()
        };

        Self {
            http,
            paths,
            status: Arc::new(RwLock::new(initial_status)),
            connect_lock: Mutex::new(()),
            recent_sent: Mutex::new(VecDeque::new()),
            user_roles: Mutex::new(HashMap::new()),
            realtime: Mutex::new(None),
            poll_task: Mutex::new(None),
            state_forward_task: Mutex::new(None),
            pending_calls: Arc::new(PendingBridgeCalls::default()),
        }
    }

    async fn record_sent_message(&self, message: &str) {
        let norm = message.trim().to_lowercase();
        if norm.is_empty() {
            return;
        }
        let now = Instant::now();
        let mut guard = self.recent_sent.lock().await;
        while guard.len() >= 50 {
            guard.pop_front();
        }
        guard.push_back((norm, now));
    }

    pub async fn is_own_recent_message(&self, username: &str, message: &str) -> bool {
        let sender = normalize_handle(username);
        let norm = message.trim().to_lowercase();

        // Primero el texto: es la única señal cuando la sesión es OAuth (no hay
        // username de sesión guardado) y evita que el bot se responda a sí mismo.
        let sent_matches = if norm.is_empty() {
            false
        } else {
            let now = Instant::now();
            let mut guard = self.recent_sent.lock().await;
            guard.retain(|(_, ts)| now.duration_since(*ts) <= Duration::from_secs(15));
            guard.iter().any(|(m, _)| m == &norm)
        };

        let oauth_user = normalize_handle(&self.status.read().await.oauth_username);

        // El streamer manda sus propios `!comandos`: solo se ignoran si además
        // del texto el emisor es la propia cuenta autorizada (el eco del mensaje
        // que envió la app). Un viewer repitiendo el texto no cae acá.
        if !oauth_user.is_empty() {
            return sent_matches && sender == oauth_user;
        }

        message_is_own(sent_matches, &sender, &[])
    }

    pub async fn clear_role_cache(&self) {
        self.user_roles.lock().await.clear();
    }

    pub async fn status(&self) -> KickStatusSnapshot {
        self.status.read().await.clone()
    }

    /// Mantiene el contador de seguidores al día cuando llega un Follow real
    /// por el feed en vivo, para que el sondeo no lo dispare dos veces.
    pub async fn note_follow(&self, reported: u64) {
        let mut guard = self.status.write().await;
        if reported > 0 {
            guard.followers = guard.followers.max(reported);
        } else {
            guard.followers = guard.followers.saturating_add(1);
        }
    }

    /// Completa los roles que el payload de chat no trae (seguidor, sub, mod)
    /// consultando el perfil del usuario en el canal. Se cachea 5 minutos y se
    /// usa solo para comandos, no para cada mensaje del chat.
    pub async fn enrich_chat_roles(&self, event: &mut KickEvent) {
        if event.kind != EventKind::Chat
            || event.test
            || event.user.username.trim().is_empty()
            || event.user.has_at_least(crate::events::ChatRole::Moderator)
        {
            return;
        }
        let slug = self.status.read().await.channel_slug.clone();
        if slug.is_empty() {
            return;
        }
        let key = format!("{slug}:{}", event.user.username.trim().to_ascii_lowercase());
        {
            let cache = self.user_roles.lock().await;
            if let Some((seen, flags)) = cache.get(&key) {
                if seen.elapsed() < Duration::from_secs(300) {
                    apply_role_flags(event, *flags);
                    return;
                }
            }
        }
        let mut url = match url::Url::parse(&format!(
            "https://kick.com/api/v2/channels/{slug}/users"
        )) {
            Ok(url) => url,
            Err(_) => return,
        };
        if url
            .path_segments_mut()
            .map(|mut segments| {
                segments.push(&event.user.username);
            })
            .is_err()
        {
            return;
        }
        let url_str = url.to_string();
        let request = self
            .http
            .get(url)
            .header("Accept", "application/json, text/plain, */*")
            .header("User-Agent", "Mozilla/5.0")
            .header("Origin", "https://kick.com")
            .header("Referer", "https://kick.com/");
        let body = match tokio::time::timeout(Duration::from_secs(2), request.send()).await {
            Ok(Ok(resp)) if resp.status().is_success() => match resp.json::<Value>().await {
                Ok(body) => body,
                Err(_) => return,
            },
            _ => {
                // Cloudflare puede rechazar el TLS de reqwest; curl.exe sí pasa.
                let Some((status, raw)) =
                    tokio::time::timeout(Duration::from_secs(2), curl_request("GET", &url_str, None))
                        .await
                        .ok()
                        .flatten()
                else {
                    return;
                };
                if !(200..300).contains(&status) {
                    return;
                }
                match serde_json::from_str::<Value>(&raw) {
                    Ok(body) => body,
                    Err(_) => return,
                }
            }
        };
        let flags = UserRoleFlags {
            follower: body
                .get("following_since")
                .is_some_and(|value| !value.is_null()),
            subscriber: body
                .get("subscribed_for")
                .and_then(Value::as_u64)
                .is_some_and(|months| months > 0),
            moderator: body
                .get("is_moderator")
                .and_then(Value::as_bool)
                .unwrap_or(false)
                || body
                    .get("is_channel_owner")
                    .and_then(Value::as_bool)
                    .unwrap_or(false),
        };
        {
            let mut cache = self.user_roles.lock().await;
            if cache.len() > 1000 {
                cache.retain(|_, (seen, _)| seen.elapsed() < Duration::from_secs(300));
            }
            cache.insert(key, (Instant::now(), flags));
        }
        apply_role_flags(event, flags);
    }

    pub async fn set_oauth_status(&self, connected: bool, name: &str) {
        let mut guard = self.status.write().await;
        guard.oauth_connected = connected;
        guard.oauth_username = name.to_string();
    }

    async fn stop_connection_tasks(&self) {
        if let Some(handle) = self.realtime.lock().await.take() {
            handle.stop();
        }
        if let Some(handle) = self.poll_task.lock().await.take() {
            handle.abort();
        }
        if let Some(handle) = self.state_forward_task.lock().await.take() {
            handle.abort();
        }
    }

    pub async fn disconnect(&self) -> KickStatusSnapshot {
        let _guard = self.connect_lock.lock().await;
        self.stop_connection_tasks().await;
        let mut guard = self.status.write().await;
        guard.state = ConnectionState::Disconnected;
        guard.error_message.clear();
        guard.clone()
    }

    pub async fn connect(
        self: &Arc<Self>,
        app: &AppHandle,
        raw_slug: &str,
        event_tx: mpsc::Sender<KickEvent>,
        on_status: Arc<dyn Fn(KickStatusSnapshot) + Send + Sync>,
    ) -> AppResult<KickStatusSnapshot> {
        let _connect_guard = self.connect_lock.lock().await;
        let slug = sanitize_channel_slug(raw_slug);
        if slug.is_empty() {
            return Err(AppError::InvalidInput(String::from("escribí el nombre de tu canal de Kick.")));
        }

        self.stop_connection_tasks().await;
        {
            let mut guard = self.status.write().await;
            guard.state = ConnectionState::Connecting;
            guard.channel_slug = slug.clone();
            guard.error_message.clear();
            on_status(guard.clone());
        }

        let resolved = match self.resolve_channel(app, &slug).await {
            Ok(info) => info,
            Err(err) => {
                let mut guard = self.status.write().await;
                guard.state = ConnectionState::Error;
                guard.error_message = err.to_string();
                on_status(guard.clone());
                return Err(err);
            }
        };

        {
            let mut guard = self.status.write().await;
            guard.channel_slug = resolved.slug.clone();
            guard.channel_id = resolved.channel_id;
            guard.chatroom_id = resolved.chatroom_id;
            guard.broadcaster_user_id = resolved.broadcaster_user_id;
            guard.is_live = resolved.is_live;
            guard.viewers = resolved.viewers;
            guard.followers = resolved.followers;
            guard.title = resolved.title.clone();
            guard.category = resolved.category.clone();
            guard.started_at = resolved.started_at;
        }

        let (state_tx, mut state_rx) = mpsc::channel::<(ConnectionState, String)>(32);
        let status_ref = Arc::clone(&self.status);
        let on_status_cb = Arc::clone(&on_status);
        let state_forward = tokio::spawn(async move {
            while let Some((conn_state, err_msg)) = state_rx.recv().await {
                let snap = {
                    let mut guard = status_ref.write().await;
                    guard.state = conn_state;
                    guard.error_message = err_msg;
                    guard.clone()
                };
                on_status_cb(snap);
            }
        });
        *self.state_forward_task.lock().await = Some(state_forward);

        let handle = spawn_realtime_listener(
            Arc::clone(self),
            app.clone(),
            resolved.slug.clone(),
            resolved.channel_id,
            resolved.chatroom_id,
            event_tx.clone(),
            state_tx,
        );
        *self.realtime.lock().await = Some(handle);

        let client_clone = Arc::clone(self);
        let slug_clone = resolved.slug.clone();
        let on_status_poll = Arc::clone(&on_status);
        let event_tx_poll = event_tx.clone();
        let poll = tokio::spawn(async move {
            let mut interval = tokio::time::interval(std::time::Duration::from_secs(POLL_INTERVAL_SECS));
            interval.tick().await;
            loop {
                interval.tick().await;
                // El estado del directo sale de la API oficial cuando hay cuenta
                // conectada: no pasa por Cloudflare. El contador de seguidores
                // solo está en la página pública, así que esa se sigue leyendo.
                let (official, page) = tokio::join!(
                    client_clone.fetch_live_official(&slug_clone),
                    client_clone.fetch_channel_http(&slug_clone),
                );
                let page = page.ok();
                if official.is_none() && page.is_none() {
                    continue;
                }
                let live = official.or_else(|| {
                    page.as_ref().map(|fresh| official::LiveInfo {
                        is_live: fresh.is_live,
                        viewers: fresh.viewers,
                        title: fresh.title.clone(),
                        category: fresh.category.clone(),
                        started_at: fresh.started_at,
                    })
                });
                let reported_followers = page.as_ref().map_or(0, |fresh| fresh.followers);
                let (snap, follower_grew, new_followers) = {
                    let mut guard = client_clone.status.write().await;
                    let previous_followers = guard.followers;
                    let new_followers = if reported_followers == 0 && previous_followers > 0 {
                        previous_followers
                    } else {
                        reported_followers
                    };
                    if let Some(live) = live {
                        guard.is_live = live.is_live;
                        guard.viewers = live.viewers;
                        guard.title = live.title;
                        guard.category = live.category;
                        guard.started_at = live.started_at;
                    }
                    guard.followers = new_followers;
                    (
                        guard.clone(),
                        follower_grew(previous_followers, reported_followers),
                        new_followers,
                    )
                };
                on_status_poll(snap);
                if follower_grew {
                    // Kick ya no publica los follows en el feed en vivo. El conteo
                    // del canal sigue siendo público: si sube entre dos sondeos,
                    // disparamos la alerta con un nombre genérico.
                    let event = polled_follow_event(&slug_clone, new_followers);
                    let _ = event_tx_poll.send(event).await;
                }
            }
        });
        *self.poll_task.lock().await = Some(poll);

        Ok(self.status().await)
    }

    /// Estado del directo por la API oficial. `None` si no hay cuenta conectada
    /// o si Kick no respondió: el sondeo cae a la página pública.
    async fn fetch_live_official(&self, slug: &str) -> Option<official::LiveInfo> {
        let tokens = oauth::load_tokens(&self.paths)?;
        let broadcaster_id = match self.status.read().await.broadcaster_user_id {
            0 if handles_match(&tokens.user_name, slug) => tokens.user_id,
            id => id,
        };
        if broadcaster_id == 0 {
            return None;
        }
        let token = oauth::valid_access_token(&self.paths).await.ok()?;
        match official::live_info(&token, broadcaster_id).await {
            Ok(info) => Some(info),
            Err(AppError::KickAuth(_)) => {
                let fresh = oauth::force_refresh(&self.paths, &token).await.ok()?;
                official::live_info(&fresh, broadcaster_id).await.ok()
            }
            Err(err) => {
                tracing::debug!(error = %err, "estado oficial no disponible; se usa la página pública");
                None
            }
        }
    }

    async fn resolve_channel(&self, app: &AppHandle, slug: &str) -> AppResult<ResolvedChannel> {
        let candidates = slug_candidates(slug);
        let mut had_non_404_error = false;
        for candidate in &candidates {
            match self.fetch_channel_http(candidate).await {
                Ok(channel) => return Ok(channel),
                Err(HttpResolveErr::NotFound) => {}
                Err(HttpResolveErr::Other) => {
                    had_non_404_error = true;
                }
            }
        }
        if !had_non_404_error {
            return Err(AppError::Kick(format!("No se encontró el canal @{slug} en Kick.")));
        }
        let primary = candidates.first().map(String::as_str).unwrap_or(slug);
        self.resolve_channel_via_webview(app, primary).await
    }

    async fn fetch_channel_http(&self, slug: &str) -> Result<ResolvedChannel, HttpResolveErr> {
        let v2_url = format!("https://kick.com/api/v2/channels/{slug}");
        let v1_url = format!("https://kick.com/api/v1/channels/{slug}");
        let mut saw_404 = false;

        if let Ok(resp) = self
            .http
            .get(&v2_url)
            .header("Accept", "application/json, text/plain, */*")
            .header("Origin", "https://kick.com")
            .header("Referer", "https://kick.com/")
            .send()
            .await
        {
            if resp.status() == reqwest::StatusCode::NOT_FOUND {
                saw_404 = true;
            } else if resp.status().is_success() {
                if let Ok(body) = resp.json::<Value>().await {
                    if let Ok(ch) = extract_resolved_channel(slug, &body) {
                        return Ok(ch);
                    }
                }
            }
        }

        if !saw_404 {
            for url in [&v2_url, &v1_url] {
                if let Some((status, raw)) = curl_request("GET", url, None).await {
                    if status == 404 {
                        saw_404 = true;
                    } else if (200..300).contains(&status) {
                        if let Ok(body) = serde_json::from_str::<Value>(&raw) {
                            if let Ok(ch) = extract_resolved_channel(slug, &body) {
                                return Ok(ch);
                            }
                        }
                    }
                }
            }
        }

        if saw_404 {
            Err(HttpResolveErr::NotFound)
        } else {
            Err(HttpResolveErr::Other)
        }
    }

    /// Negocia el feed en vivo. Primero intenta HTTP (rápido); si Cloudflare
    /// rechaza el cliente, hace el mismo pedido desde una ventana oculta en
    /// kick.com, que es el origen que Kick exige.
    pub(crate) async fn realtime_config(
        &self,
        app: &AppHandle,
        slug: &str,
        channel_id: u64,
    ) -> Option<RealtimeConfig> {
        if let Some(config) = self.negotiate_realtime_http(channel_id).await {
            return Some(config);
        }
        match self
            .negotiate_realtime_via_webview(app, slug, channel_id)
            .await
        {
            Ok(config) => Some(config),
            Err(err) => {
                tracing::warn!(error = %err, "no se pudo negociar el feed en vivo de Kick");
                None
            }
        }
    }

    async fn negotiate_realtime_http(&self, channel_id: u64) -> Option<RealtimeConfig> {
        let client = reqwest::Client::builder()
            .use_rustls_tls()
            .http1_only()
            .timeout(Duration::from_secs(15))
            .user_agent(
                "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/134.0.0.0 Safari/537.36",
            )
            .build()
            .ok()?;
        let client_id = uuid::Uuid::new_v4().to_string();
        let payload = serde_json::json!({
            "client": { "id": &client_id, "type": "web" },
            "capabilities": {
                "accepted_providers": [{ "provider": "centrifugo" }]
            }
        });
        let urls = [
            format!("https://web.kick.com/api/v1/realtime/channels/{channel_id}/chat/connection"),
            String::from("https://web.kick.com/api/v1/realtime/connection"),
        ];
        for url in urls {
            let Ok(resp) = client
                .post(&url)
                .header("Accept", "application/json")
                .header("Origin", "https://kick.com")
                .header("Referer", "https://kick.com/")
                .json(&payload)
                .send()
                .await
            else {
                continue;
            };
            if !resp.status().is_success() {
                continue;
            }
            let Ok(body) = resp.json::<Value>().await else {
                continue;
            };
            let Some(offers) = parse_realtime_connection(&body) else {
                continue;
            };
            if let Some(url) = offers.centrifugo {
                if let Some(token) = fetch_guest_token(&client, &client_id).await {
                    return Some(RealtimeConfig::Centrifugo { url, token });
                }
            }
        }
        None
    }

    async fn negotiate_realtime_via_webview(
        &self,
        app: &AppHandle,
        slug: &str,
        channel_id: u64,
    ) -> AppResult<RealtimeConfig> {
        let (call_id, rx) = self.pending_calls.register().await;
        let label = format!("kick-realtime-{}", &call_id[..8]);
        let target_url = format!("https://kick.com/api/v2/channels/{slug}")
            .parse()
            .map_err(|err| AppError::Kick(format!("invalid realtime url: {err}")))?;
        let client_id = uuid::Uuid::new_v4().to_string();
        let init_script = r#"(() => {
            const callId = "__CALL_ID__";
            const clientId = "__CLIENT_ID__";
            const channelId = __CHANNEL_ID__;
            const done = (ok, payload, error) => {
                try {
                    window.__TAURI_INTERNALS__.invoke('kick_bridge_callback', { callId, ok, payload, error }).catch(() => {});
                } catch (_) {}
            };
            const run = async () => {
                try {
                    const headers = { 'Content-Type': 'application/json', 'Accept': 'application/json' };
                    const body = {
                        client: { id: clientId, type: 'web' },
                        capabilities: { accepted_providers: [{ provider: 'centrifugo' }] }
                    };
                    const connRes = await fetch(`https://web.kick.com/api/v1/realtime/channels/${channelId}/chat/connection`, {
                        method: 'POST', headers, body: JSON.stringify(body), credentials: 'omit', cache: 'no-store'
                    });
                    if (!connRes.ok) throw new Error('conexión HTTP ' + connRes.status);
                    const conn = await connRes.json();
                    const connections = (conn && conn.data && conn.data.connections) || [];
                    const cent = connections.find((c) => c && c.provider === 'centrifugo');
                    if (cent && cent.credentials && cent.credentials.url) {
                        const tokenRes = await fetch('https://web.kick.com/api/v1/realtime/auth/connection', {
                            method: 'POST', headers, body: JSON.stringify({ client_id: clientId }), credentials: 'omit', cache: 'no-store'
                        });
                        if (!tokenRes.ok) throw new Error('token HTTP ' + tokenRes.status);
                        const tokenBody = await tokenRes.json();
                        const token = tokenBody && tokenBody.data && tokenBody.data.token;
                        if (!token) throw new Error('token vacío');
                        done(true, { provider: 'centrifugo', url: cent.credentials.url, token });
                        return;
                    }
                    throw new Error('Kick no ofreció Centrifugo');
                } catch (err) {
                    done(false, null, String(err && err.message ? err.message : err));
                }
            };
            if (document.readyState === 'loading') {
                window.addEventListener('DOMContentLoaded', run, { once: true });
            } else {
                run();
            }
        })();"#
            .replace("__CALL_ID__", &call_id)
            .replace("__CLIENT_ID__", &client_id)
            .replace("__CHANNEL_ID__", &channel_id.to_string());

        let builder = WebviewWindowBuilder::new(app, &label, WebviewUrl::External(target_url))
            .title("Kick Realtime")
            .visible(false)
            .focused(false)
            .skip_taskbar(true)
            .initialization_script(&init_script);
        let window = match builder.build() {
            Ok(window) => window,
            Err(err) => {
                self.pending_calls.remove(&call_id).await;
                return Err(AppError::Window(err.to_string()));
            }
        };

        let outcome = tokio::time::timeout(Duration::from_secs(20), rx).await;
        if outcome.is_err() {
            self.pending_calls.remove(&call_id).await;
        }
        let _ = window.close();

        match outcome {
            Ok(Ok(Ok(value))) => parse_realtime_bridge_payload(&value),
            Ok(Ok(Err(message))) => Err(AppError::Kick(message)),
            _ => Err(AppError::Kick(String::from(
                "timeout negociando el feed en vivo",
            ))),
        }
    }

    async fn resolve_channel_via_webview(&self, app: &AppHandle, slug: &str) -> AppResult<ResolvedChannel> {
        let (call_id, rx) = self.pending_calls.register().await;
        let label = format!("kick-resolver-{}", &call_id[..8]);
        let target_url = format!("https://kick.com/api/v2/channels/{slug}")
            .parse()
            .map_err(|err| AppError::Kick(format!("invalid url: {err}")))?;

        let init_script = format!(
            r#"(() => {{
                const tryRead = () => {{
                    try {{
                        const raw = (document.body?.innerText || '').trim();
                        if (!raw.startsWith('{{') && !raw.startsWith('[')) return false;
                        const parsed = JSON.parse(raw);
                        if (!window.__TAURI_INTERNALS__?.invoke) return false;
                        window.__TAURI_INTERNALS__.invoke('kick_bridge_callback', {{ callId: '{call_id}', ok: true, payload: parsed }});
                        return true;
                    }} catch {{
                        return false;
                    }}
                }};
                const startPolling = () => {{
                    if (tryRead()) return;
                    let tries = 0;
                    const timer = setInterval(() => {{
                        tries += 1;
                        if (tryRead() || tries > 30) clearInterval(timer);
                    }}, 400);
                }};
                if (document.readyState === 'loading') {{
                    window.addEventListener('DOMContentLoaded', startPolling, {{ once: true }});
                }} else {{
                    startPolling();
                }}
            }})();"#
        );

        let builder = WebviewWindowBuilder::new(app, &label, WebviewUrl::External(target_url))
            .title("Kick Resolver")
            .visible(false)
            .focused(false)
            .skip_taskbar(true)
            .initialization_script(&init_script);
        let window = match builder.build() {
            Ok(w) => w,
            Err(err) => {
                self.pending_calls.remove(&call_id).await;
                return Err(AppError::Window(err.to_string()));
            }
        };

        let outcome = tokio::time::timeout(std::time::Duration::from_secs(RESOLVE_TIMEOUT_SECS), rx).await;
        if outcome.is_err() {
            self.pending_calls.remove(&call_id).await;
        }
        let _ = window.close();

        match outcome {
            Ok(Ok(Ok(val))) => extract_resolved_channel(slug, &val),
            Ok(Ok(Err(msg))) => Err(AppError::Kick(msg)),
            _ => Err(AppError::Kick(format!(
                "Kick no respondió al buscar @{slug}. Revisá tu conexión y probá de nuevo."
            ))),
        }
    }

    pub async fn send_chat_message(&self, app: &AppHandle, message: &str) -> AppResult<()> {
        let snap = self.status().await;
        if snap.chatroom_id == 0 || snap.channel_id == 0 {
            return Err(AppError::Kick(String::from(
                "conectá tu canal antes de escribir en el chat.",
            )));
        }
        // La página v2 a veces no trae `user_id`. Si la cuenta autorizada es
        // la del canal, su id es el broadcaster y podemos mandar igual.
        let broadcaster_id = if snap.broadcaster_user_id != 0 {
            snap.broadcaster_user_id
        } else {
            let token = self.access_token(app).await?;
            match official::authorized_user(&token).await {
                Ok((id, name)) if handles_match(&name, &snap.channel_slug) => id,
                _ => 0,
            }
        };
        if broadcaster_id == 0 {
            return Err(AppError::Kick(String::from(
                "no se pudo identificar tu canal en Kick. Desconectá y volvé a conectar el canal.",
            )));
        }
        if snap.broadcaster_user_id == 0 {
            self.status.write().await.broadcaster_user_id = broadcaster_id;
        }
        // Se registra antes de enviar: el eco puede llegar primero.
        self.record_sent_message(message).await;
        self.with_token(app, |token| async move {
            official::send_chat(&token, broadcaster_id, message).await
        })
        .await
    }

    pub async fn delete_message(&self, app: &AppHandle, message_id: &str) -> AppResult<()> {
        if message_id.trim().is_empty() {
            return Err(AppError::InvalidInput(String::from("falta el id del mensaje.")));
        }
        self.with_token(app, |token| async move {
            official::delete_message(&token, message_id).await
        })
        .await
    }

    async fn access_token(&self, app: &AppHandle) -> AppResult<String> {
        let result = oauth::valid_access_token(&self.paths).await;
        self.sync_lost_session(app, &result).await;
        result
    }

    /// Corre un pedido a la API oficial. Si Kick responde 401 con un token que
    /// creíamos vigente, renueva una vez y reintenta antes de rendirse.
    async fn with_token<T, F, Fut>(&self, app: &AppHandle, op: F) -> AppResult<T>
    where
        F: Fn(String) -> Fut,
        Fut: std::future::Future<Output = AppResult<T>>,
    {
        let token = self.access_token(app).await?;
        let result = match op(token.clone()).await {
            Err(AppError::KickAuth(_)) => match oauth::force_refresh(&self.paths, &token).await {
                Ok(fresh) => op(fresh).await,
                Err(err) => Err(err),
            },
            other => other,
        };
        self.sync_lost_session(app, &result).await;
        result
    }

    /// Si el refresh fue rechazado, la sesión se borró del disco: reflejarlo
    /// en la interfaz para que vuelva a ofrecer "Conectar con Kick".
    async fn sync_lost_session<T>(&self, app: &AppHandle, result: &AppResult<T>) {
        if !matches!(result, Err(AppError::KickAuth(_))) || oauth::load_tokens(&self.paths).is_some() {
            return;
        }
        if !self.status.read().await.oauth_connected {
            return;
        }
        self.set_oauth_status(false, "").await;
        let _ = app.emit("kickflip:status", &self.status().await);
    }
}

/// Kick usa indistintamente `_` y `-` en los handles. Normalizar evita que
/// "mi-canal" y "mi_canal" se traten como cuentas distintas.
pub fn normalize_handle(raw: &str) -> String {
    raw.trim().to_ascii_lowercase().replace('_', "-")
}

fn handles_match(left: &str, right: &str) -> bool {
    normalize_handle(left) == normalize_handle(right)
}

/// Un mensaje es propio si acabamos de mandar ese mismo texto o si lo mandó una
/// cuenta que nos pertenece (bot legacy o la autorizada por OAuth).
fn message_is_own(sent_text_matches: bool, sender_lower: &str, own_users: &[String]) -> bool {
    sent_text_matches
        || (!sender_lower.is_empty() && own_users.iter().any(|user| user == sender_lower))
}

#[derive(Debug)]
enum HttpResolveErr {
    NotFound,
    Other,
}

async fn curl_request(method: &str, url: &str, json_body: Option<&str>) -> Option<(u16, String)> {
    let mut cmd = tokio::process::Command::new("curl.exe");
    #[cfg(windows)]
    {
        cmd.creation_flags(0x08000000);
    }
    cmd.args([
        "-sS",
        "-m",
        "10",
        "-w",
        "\n%{http_code}",
        "-X",
        method,
        "-H",
        "Accept: application/json, text/plain, */*",
        "-H",
        "Origin: https://kick.com",
        "-H",
        "Referer: https://kick.com/",
        "-A",
        "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/134.0.0.0 Safari/537.36",
    ]);
    if let Some(body) = json_body {
        cmd.args(["-H", "Content-Type: application/json", "-d", body]);
    }
    cmd.arg(url);

    let output = tokio::time::timeout(Duration::from_secs(12), cmd.output())
        .await
        .ok()?
        .ok()?;
    let text = String::from_utf8_lossy(&output.stdout);
    let (body, code_str) = text.trim_end().rsplit_once('\n')?;
    let status = code_str.trim().parse::<u16>().ok()?;
    Some((status, body.to_string()))
}

pub fn slug_candidates(slug: &str) -> Vec<String> {
    let mut list = Vec::with_capacity(2);
    if slug.contains('_') {
        list.push(slug.replace('_', "-"));
        list.push(slug.to_string());
    } else {
        list.push(slug.to_string());
        if slug.contains('-') {
            let alt = slug.replace('-', "_");
            if alt != slug {
                list.push(alt);
            }
        }
    }
    list.dedup();
    list
}

async fn fetch_guest_token(client: &reqwest::Client, client_id: &str) -> Option<String> {
    let resp = client
        .post("https://web.kick.com/api/v1/realtime/auth/connection")
        .header("Accept", "application/json")
        .header("Origin", "https://kick.com")
        .header("Referer", "https://kick.com/")
        .json(&serde_json::json!({ "client_id": client_id }))
        .send()
        .await
        .ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let body: Value = resp.json().await.ok()?;
    body.get("data")?
        .get("token")?
        .as_str()
        .filter(|token| !token.is_empty())
        .map(str::to_string)
}

#[derive(Debug, PartialEq, Eq)]
struct RealtimeOffers {
    centrifugo: Option<String>,
}

fn parse_realtime_connection(body: &Value) -> Option<RealtimeOffers> {
    let conns = body.get("data")?.get("connections")?.as_array()?;
    let mut offers = RealtimeOffers { centrifugo: None };
    for conn in conns {
        let creds = conn.get("credentials");
        if conn.get("provider").and_then(Value::as_str) == Some("centrifugo") {
            if let Some(url) = creds
                .and_then(|c| c.get("url"))
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|url| !url.is_empty())
            {
                offers.centrifugo = Some(url.to_string());
            }
        }
    }
    offers.centrifugo.as_ref()?;
    Some(offers)
}

fn apply_role_flags(event: &mut KickEvent, flags: UserRoleFlags) {
    for (enabled, role) in [
        (flags.follower, crate::events::ChatRole::Follower),
        (flags.subscriber, crate::events::ChatRole::Subscriber),
        (flags.moderator, crate::events::ChatRole::Moderator),
    ] {
        if enabled && !event.user.roles.contains(&role) {
            event.user.roles.push(role);
        }
    }
}

/// Sin un conteo previo no hay forma de saber si creció: el primer fetch no
/// debe disparar un follow falso.
fn follower_grew(previous: u64, reported: u64) -> bool {
    if previous == 0 {
        return false;
    }
    let current = if reported == 0 { previous } else { reported };
    current > previous
}

fn polled_follow_event(slug: &str, followers: u64) -> KickEvent {
    KickEvent {
        id: format!("follow-poll:{slug}:{}", Utc::now().timestamp_millis()),
        kind: EventKind::Follow,
        timestamp: Utc::now(),
        user: ChatUser {
            username: String::new(),
            display_name: String::from("Nuevo seguidor"),
            ..Default::default()
        },
        amount: followers,
        ..Default::default()
    }
}

/// Descarta follows viejos del feed en vivo comparándolos con el contador.
/// Los que vienen del sondeo NO se comparan: el sondeo ya escribió el contador
/// nuevo antes de emitir el evento, así que compararlos los tiraría siempre.
pub fn follow_event_is_stale(event: &KickEvent, current_followers: u64) -> bool {
    if event.kind != EventKind::Follow || event.test {
        return false;
    }
    if event.id.starts_with("follow-poll:") {
        return false;
    }
    event.amount > 0 && event.amount <= current_followers
}

fn parse_realtime_bridge_payload(value: &Value) -> AppResult<RealtimeConfig> {
    match value.get("provider").and_then(Value::as_str) {
        Some("centrifugo") => {
            let url = value
                .get("url")
                .and_then(Value::as_str)
                .filter(|url| !url.is_empty())
                .ok_or_else(|| AppError::Kick(String::from("Centrifugo sin URL")))?;
            let token = value
                .get("token")
                .and_then(Value::as_str)
                .filter(|token| !token.is_empty())
                .ok_or_else(|| AppError::Kick(String::from("Centrifugo sin token")))?;
            Ok(RealtimeConfig::Centrifugo {
                url: url.to_string(),
                token: token.to_string(),
            })
        }
        _ => Err(AppError::Kick(String::from(
            "respuesta de tiempo real inválida",
        ))),
    }
}

pub fn extract_resolved_channel(slug: &str, body: &Value) -> AppResult<ResolvedChannel> {
    let canonical_slug = body
        .get("slug")
        .and_then(Value::as_str)
        .map(sanitize_channel_slug)
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| slug.to_string());
    let channel_id = body
        .get("id")
        .and_then(Value::as_u64)
        .ok_or_else(|| AppError::Kick(format!("no se encontró el canal @{slug} en Kick.")))?;
    let chatroom_id = body
        .get("chatroom")
        .and_then(|c| c.get("id"))
        .and_then(Value::as_u64)
        .ok_or_else(|| AppError::Kick(format!("el canal @{slug} no tiene chat disponible.")))?;
    let broadcaster_user_id = body
        .get("user_id")
        .and_then(Value::as_u64)
        .or_else(|| {
            body.get("user")
                .and_then(|user| user.get("id"))
                .and_then(Value::as_u64)
        })
        .unwrap_or(0);

    let livestream = body.get("livestream");
    let is_live = livestream
        .and_then(|ls| ls.get("is_live"))
        .and_then(Value::as_bool)
        .unwrap_or_else(|| livestream.is_some_and(|v| !v.is_null()));
    let viewers = livestream
        .and_then(|ls| ls.get("viewer_count"))
        .and_then(Value::as_u64)
        .unwrap_or(0);
    let title = livestream
        .and_then(|ls| ls.get("session_title"))
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let category = livestream
        .and_then(|ls| ls.get("categories"))
        .and_then(Value::as_array)
        .and_then(|arr| arr.first())
        .and_then(|cat| cat.get("name"))
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let started_at = livestream
        .and_then(|ls| ls.get("created_at"))
        .and_then(Value::as_str)
        .and_then(|raw| {
            DateTime::parse_from_rfc3339(raw)
                .ok()
                .map(|dt| dt.with_timezone(&Utc))
                .or_else(|| {
                    chrono::NaiveDateTime::parse_from_str(raw, "%Y-%m-%d %H:%M:%S")
                        .ok()
                        .map(|ndt| ndt.and_utc())
                })
        });
    let followers = body
        .get("followers_count")
        .or_else(|| body.get("followersCount"))
        .and_then(Value::as_u64)
        .unwrap_or(0);

    Ok(ResolvedChannel {
        slug: canonical_slug,
        channel_id,
        chatroom_id,
        broadcaster_user_id,
        is_live,
        viewers,
        followers,
        title,
        category,
        started_at,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extract_resolved_channel_reads_live_metadata() {
        let json = serde_json::json!({
            "id": 98765,
            "user_id": 43210,
            "slug": "tomas-kj4",
            "followers_count": 4321,
            "chatroom": { "id": 55511 },
            "livestream": {
                "is_live": true,
                "viewer_count": 120,
                "session_title": "Rankeds y kickflips",
                "created_at": "2026-11-29 03:00:46",
                "categories": [{ "name": "Just Chatting" }]
            }
        });
        let resolved = extract_resolved_channel("tomas_kj4", &json).expect("resolved");
        assert_eq!(resolved.slug, "tomas-kj4");
        assert_eq!(resolved.channel_id, 98765);
        assert_eq!(resolved.chatroom_id, 55511);
        assert_eq!(resolved.broadcaster_user_id, 43210);
        assert!(resolved.is_live);
        assert_eq!(resolved.viewers, 120);
        assert_eq!(resolved.followers, 4321);
        assert_eq!(resolved.category, "Just Chatting");
        assert!(resolved.started_at.is_some());
    }

    #[test]
    fn own_messages_are_detected_by_text_or_by_known_account() {
        let known = vec![String::from("kickflipbot"), String::from("streamer")];
        // OAuth: el texto sigue siendo la señal más rápida.
        assert!(message_is_own(true, "cualquiera", &known));
        // Cuenta conocida (bot legacy u OAuth): propio aunque el texto no coincida.
        assert!(message_is_own(false, "kickflipbot", &known));
        assert!(message_is_own(false, "streamer", &known));
        // Otro usuario: no es propio.
        assert!(!message_is_own(false, "viewer", &known));
        // Sender vacío no debe matchear contra una lista vacía.
        assert!(!message_is_own(false, "", &[]));
    }

    #[test]
    fn slug_candidates_tries_hyphen_for_underscore() {
        assert_eq!(slug_candidates("tomas_kj4"), vec!["tomas-kj4", "tomas_kj4"]);
        assert_eq!(slug_candidates("tomas-kj4"), vec!["tomas-kj4", "tomas_kj4"]);
        assert_eq!(slug_candidates("westcol"), vec!["westcol"]);
    }

    #[test]
    fn parse_realtime_connection_reads_centrifugo() {
        let json = serde_json::json!({
            "data": {
                "connections": [
                    {
                        "provider": "pusher",
                        "credentials": { "app_key": "key", "cluster": "us2" }
                    },
                    {
                        "provider": "centrifugo",
                        "credentials": { "url": "wss://realtime.us-east-1.platform.kick.com/connection/websocket" }
                    }
                ]
            }
        });
        assert_eq!(
            parse_realtime_connection(&json),
            Some(RealtimeOffers {
                centrifugo: Some(String::from(
                    "wss://realtime.us-east-1.platform.kick.com/connection/websocket"
                ))
            })
        );
    }

    #[test]
    fn parse_realtime_connection_rejects_empty_answers() {
        let json = serde_json::json!({ "data": { "connections": [] } });
        assert_eq!(parse_realtime_connection(&json), None);
    }

    #[test]
    fn polled_follow_event_is_a_follow_for_the_alert_matcher() {
        let event = polled_follow_event("canal", 42);
        assert_eq!(event.kind, EventKind::Follow);
        assert_eq!(event.amount, 42);
        assert_eq!(event.user.display_name, "Nuevo seguidor");
        assert!(!event.test);

        let rules = vec![crate::config::AlertRule {
            id: String::from("follow"),
            event_kind: EventKind::Follow,
            enabled: true,
            title_template: String::from("¡{user} siguió!"),
            ..Default::default()
        }];
        let mut matcher = crate::alerts::AlertMatcher::new();
        let alert = matcher
            .match_and_build(&rules, &event, 3877, "token")
            .expect("la alerta de follow debe dispararse");
        assert_eq!(alert.title, "¡Nuevo seguidor siguió!");
    }

    #[test]
    fn the_counter_guard_does_not_discard_polled_follows() {
        // El sondeo escribe el contador nuevo antes de emitir el evento: si se
        // comparara contra el status, todo follow del sondeo se descartaría.
        let polled = polled_follow_event("canal", 43);
        assert!(!follow_event_is_stale(&polled, 43));
        assert!(!follow_event_is_stale(&polled, 40));

        // Un Follow del feed con contador viejo sí se descarta.
        let feed = KickEvent {
            id: String::from("follow-old"),
            kind: EventKind::Follow,
            amount: 41,
            ..Default::default()
        };
        assert!(follow_event_is_stale(&feed, 43));
        // Sin contador (FollowEvent con nombre) siempre pasa.
        let named = KickEvent {
            id: String::from("follow-named"),
            kind: EventKind::Follow,
            amount: 0,
            ..Default::default()
        };
        assert!(!follow_event_is_stale(&named, 43));
    }

    #[test]
    fn parse_realtime_bridge_payload_reads_centrifugo() {
        let payload = serde_json::json!({
            "provider": "centrifugo",
            "url": "wss://realtime.us-east-1.platform.kick.com/connection/websocket",
            "token": "jwt"
        });
        let RealtimeConfig::Centrifugo { url, token } =
            parse_realtime_bridge_payload(&payload).expect("config");
        assert!(url.contains("platform.kick.com"));
        assert_eq!(token, "jwt");
    }

    #[test]
    fn handles_normalize_underscores_and_case() {
        assert_eq!(normalize_handle("  Alvaro_99 "), "alvaro-99");
        assert!(handles_match("Alvaro_99", "alvaro-99"));
        assert!(handles_match("tomas-kj4", "Tomas_KJ4"));
        assert!(!handles_match("alvaro", "otro"));
    }

    #[tokio::test]
    async fn own_messages_require_text_and_oauth_sender() {
        let dir = tempfile::tempdir().expect("tempdir");
        let paths = AppPaths::from_root(dir.path()).expect("paths");
        let client = KickClient::new(paths);
        client.status.write().await.oauth_username = String::from("Alvaro_99");

        client.record_sent_message("!hola").await;
        // El eco del propio bot se ignora...
        assert!(client.is_own_recent_message("alvaro-99", "!hola").await);
        // ...pero un viewer que repite el texto no.
        assert!(!client.is_own_recent_message("viewer", "!hola").await);
        // Y el streamer puede usar comandos que no mandó la app.
        assert!(!client.is_own_recent_message("alvaro_99", "!otro").await);
    }

    #[test]
    fn follower_growth_ignores_the_first_poll() {
        assert!(!follower_grew(0, 120));
        assert!(follower_grew(120, 121));
        assert!(!follower_grew(120, 120));
        assert!(!follower_grew(120, 0));
    }

    #[ignore]
    #[tokio::test]
    async fn live_enriches_follower_roles() {
        let dir = tempfile::tempdir().expect("tempdir");
        let paths = AppPaths::from_root(dir.path()).expect("paths");
        let client = KickClient::new(paths);
        client.status.write().await.channel_slug = String::from("absi");
        let mut event = KickEvent {
            kind: EventKind::Chat,
            user: ChatUser {
                username: String::from("xothman1"),
                ..Default::default()
            },
            ..Default::default()
        };
        client.enrich_chat_roles(&mut event).await;
        assert!(
            event
                .user
                .roles
                .contains(&crate::events::ChatRole::Follower),
            "roles: {:?}",
            event.user.roles
        );
    }

    #[ignore]
    #[tokio::test]
    async fn live_resolve_tomas_kj4() {
        let dir = tempfile::tempdir().expect("tempdir");
        let paths = AppPaths::from_root(dir.path()).expect("paths");
        let client = KickClient::new(paths);
        let ch = client
            .fetch_channel_http("tomas-kj4")
            .await
            .unwrap_or_else(|_| panic!("failed resolving tomas-kj4"));
        let realtime = client.negotiate_realtime_http(ch.channel_id).await;
        println!(
            "RESOLVED slug={} channel_id={} chatroom_id={} realtime={:?}",
            ch.slug, ch.channel_id, ch.chatroom_id, realtime
        );
        assert_eq!(ch.slug, "tomas-kj4");
        assert!(realtime.is_some());
    }
}
