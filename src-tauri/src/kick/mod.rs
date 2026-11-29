pub mod oauth;
pub mod official;
pub mod parser;
pub mod pusher;

use crate::config::{sanitize_channel_slug, AppPaths};
use crate::error::{AppError, AppResult};
use crate::events::{ConnectionState, KickEvent, KickStatusSnapshot, SessionStatus};
use chrono::{DateTime, Utc};
use pusher::{spawn_pusher_listener, PusherHandle};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindowBuilder};
use tokio::sync::{mpsc, oneshot, Mutex, RwLock};
use tokio::task::JoinHandle;

const RESOLVE_TIMEOUT_SECS: u64 = 18;
const ACTION_TIMEOUT_SECS: u64 = 12;
const POLL_INTERVAL_SECS: u64 = 25;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SessionKind {
    Streamer,
    Bot,
}

impl SessionKind {
    pub fn window_label(self) -> &'static str {
        match self {
            Self::Streamer => "kick-auth-streamer",
            Self::Bot => "kick-auth-bot",
        }
    }

    pub fn profile_dir(self, paths: &AppPaths) -> PathBuf {
        match self {
            Self::Streamer => paths.streamer_profile_dir.clone(),
            Self::Bot => paths.bot_profile_dir.clone(),
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ResolvedChannel {
    pub slug: String,
    pub channel_id: u64,
    pub chatroom_id: u64,
    pub is_live: bool,
    pub viewers: u64,
    pub followers: u64,
    pub title: String,
    pub category: String,
    pub started_at: Option<DateTime<Utc>>,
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
    eval_locks: [Mutex<()>; 2],
    recent_sent: Mutex<VecDeque<(String, Instant)>>,
    pusher: Mutex<Option<PusherHandle>>,
    poll_task: Mutex<Option<JoinHandle<()>>>,
    state_forward_task: Mutex<Option<JoinHandle<()>>>,
    /// Username de la cuenta OAuth autorizada (vacío si no hay OAuth).
    own_username: RwLock<String>,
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

        let own_username = oauth::load_tokens(&paths)
            .map(|tokens| tokens.user_name)
            .unwrap_or_default();

        Self {
            http,
            paths,
            status: Arc::new(RwLock::new(KickStatusSnapshot::default())),
            connect_lock: Mutex::new(()),
            eval_locks: [Mutex::new(()), Mutex::new(())],
            recent_sent: Mutex::new(VecDeque::new()),
            pusher: Mutex::new(None),
            poll_task: Mutex::new(None),
            state_forward_task: Mutex::new(None),
            own_username: RwLock::new(own_username),
            pending_calls: Arc::new(PendingBridgeCalls::default()),
        }
    }

    fn eval_lock(&self, kind: SessionKind) -> &Mutex<()> {
        match kind {
            SessionKind::Streamer => &self.eval_locks[0],
            SessionKind::Bot => &self.eval_locks[1],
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
        let sender = username.trim().to_ascii_lowercase();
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

        let bot_user = {
            let snap = self.status.read().await;
            snap.bot_session
                .logged_in
                .then(|| snap.bot_session.username.trim().to_ascii_lowercase())
        };
        let oauth_user = self.own_username.read().await.trim().to_ascii_lowercase();

        let mut own_users: Vec<String> = Vec::with_capacity(2);
        if let Some(bot) = bot_user {
            own_users.push(bot);
        }
        if !oauth_user.is_empty() {
            own_users.push(oauth_user);
        }

        message_is_own(sent_matches, &sender, &own_users)
    }

    pub async fn close_session_windows(&self, app: &AppHandle) {
        for label in [SessionKind::Streamer.window_label(), SessionKind::Bot.window_label()] {
            if let Some(win) = app.get_webview_window(label) {
                let _ = win.close();
            }
        }
    }

    pub async fn status(&self) -> KickStatusSnapshot {
        self.status.read().await.clone()
    }

    pub async fn set_own_username(&self, name: &str) {
        *self.own_username.write().await = name.to_string();
    }

    pub async fn set_session_status(&self, kind: SessionKind, session: SessionStatus) {
        let mut guard = self.status.write().await;
        match kind {
            SessionKind::Streamer => guard.streamer_session = session,
            SessionKind::Bot => guard.bot_session = session,
        }
    }

    async fn stop_connection_tasks(&self) {
        if let Some(handle) = self.pusher.lock().await.take() {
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
        pusher_cluster: &str,
        pusher_key: &str,
        event_tx: mpsc::Sender<KickEvent>,
        on_status: Arc<dyn Fn(KickStatusSnapshot) + Send + Sync>,
    ) -> AppResult<KickStatusSnapshot> {
        let _connect_guard = self.connect_lock.lock().await;
        let slug = sanitize_channel_slug(raw_slug);
        if slug.is_empty() {
            return Err(AppError::InvalidInput(String::from("channel slug is empty")));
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

        let (live_cluster, live_key) = self
            .fetch_realtime_pusher_config(resolved.channel_id)
            .await
            .unwrap_or_else(|| (pusher_cluster.to_string(), pusher_key.to_string()));

        let handle = spawn_pusher_listener(
            live_cluster,
            live_key,
            resolved.channel_id,
            resolved.chatroom_id,
            event_tx.clone(),
            state_tx,
        );
        *self.pusher.lock().await = Some(handle);

        let client_clone = Arc::clone(self);
        let slug_clone = resolved.slug.clone();
        let on_status_poll = Arc::clone(&on_status);
        let poll = tokio::spawn(async move {
            let mut interval = tokio::time::interval(std::time::Duration::from_secs(POLL_INTERVAL_SECS));
            interval.tick().await;
            loop {
                interval.tick().await;
                if let Ok(fresh) = client_clone.fetch_channel_http(&slug_clone).await {
                    let snap = {
                        let mut guard = client_clone.status.write().await;
                        guard.is_live = fresh.is_live;
                        guard.viewers = fresh.viewers;
                        guard.followers = fresh.followers;
                        guard.title = fresh.title;
                        guard.category = fresh.category;
                        guard.started_at = fresh.started_at;
                        guard.clone()
                    };
                    on_status_poll(snap);
                }
            }
        });
        *self.poll_task.lock().await = Some(poll);

        Ok(self.status().await)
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

    async fn fetch_realtime_pusher_config(&self, channel_id: u64) -> Option<(String, String)> {
        let url = format!(
            "https://web.kick.com/api/v1/realtime/channels/{channel_id}/chat/connection"
        );
        let payload = serde_json::json!({
            "client": { "id": "kickflip", "type": "web" },
            "capabilities": { "accepted_providers": [{ "provider": "pusher" }] }
        });
        if let Ok(resp) = self
            .http
            .post(&url)
            .header("Accept", "application/json")
            .header("Origin", "https://kick.com")
            .header("Referer", "https://kick.com/")
            .json(&payload)
            .send()
            .await
        {
            if resp.status().is_success() {
                if let Ok(body) = resp.json::<Value>().await {
                    if let Some(parsed) = parse_realtime_pusher_config(&body) {
                        return Some(parsed);
                    }
                }
            }
        }

        let payload_str = payload.to_string();
        let (status, raw) = curl_request("POST", &url, Some(&payload_str)).await?;
        if !(200..300).contains(&status) {
            return None;
        }
        let body: Value = serde_json::from_str(&raw).ok()?;
        parse_realtime_pusher_config(&body)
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
            _ => Err(AppError::Kick(format!("timeout resolving kick channel @{slug}"))),
        }
    }

    pub fn open_login_window(&self, app: &AppHandle, kind: SessionKind) -> AppResult<()> {
        let label = kind.window_label();
        if let Some(existing) = app.get_webview_window(label) {
            let _ = existing.show();
            let _ = existing.set_focus();
            return Ok(());
        }

        let target: url::Url = "https://kick.com"
            .parse()
            .map_err(|err| AppError::Window(format!("invalid url: {err}")))?;
        let profile_dir = kind.profile_dir(&self.paths);
        let title = match kind {
            SessionKind::Streamer => "KickFlip — Iniciar sesión en Kick (Streamer)",
            SessionKind::Bot => "KickFlip — Iniciar sesión en Kick (Cuenta Bot)",
        };

        WebviewWindowBuilder::new(app, label, WebviewUrl::External(target))
            .title(title)
            .inner_size(920.0, 760.0)
            .data_directory(profile_dir)
            .build()
            .map_err(|err| AppError::Window(err.to_string()))?;

        Ok(())
    }

    pub async fn refresh_session_status(&self, app: &AppHandle, kind: SessionKind) -> AppResult<SessionStatus> {
        let script = r#"
            fetch('https://kick.com/api/v1/user', { credentials: 'include' })
              .then(r => r.ok ? r.json() : null)
              .then(u => ({ loggedIn: Boolean(u && u.username), username: u?.username || '' }))
              .catch(() => ({ loggedIn: false, username: '' }))
        "#;
        let val = self.eval_in_session(app, kind, script).await?;
        let status = SessionStatus {
            logged_in: val.get("loggedIn").and_then(Value::as_bool).unwrap_or(false),
            username: val
                .get("username")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string(),
        };
        self.set_session_status(kind, status.clone()).await;
        Ok(status)
    }

    pub async fn logout_session(&self, app: &AppHandle, kind: SessionKind) -> AppResult<()> {
        if let Some(win) = app.get_webview_window(kind.window_label()) {
            let _ = win.close();
            tokio::time::sleep(Duration::from_millis(350)).await;
        }
        let dir = kind.profile_dir(&self.paths);
        if dir.exists() {
            for _ in 0..4 {
                if tokio::fs::remove_dir_all(&dir).await.is_ok() {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(250)).await;
            }
            let _ = tokio::fs::create_dir_all(&dir).await;
        }
        self.set_session_status(kind, SessionStatus::default()).await;
        Ok(())
    }

    pub async fn send_chat_message(&self, app: &AppHandle, message: &str) -> AppResult<()> {
        let snap = self.status().await;
        if snap.chatroom_id == 0 || snap.channel_id == 0 {
            return Err(AppError::Kick(String::from("not connected to a chatroom")));
        }

        // Con OAuth se manda por la API pública: sin webview, sin cookies, y la
        // cuenta autorizada es la que habla (streamer o bot, indistinto).
        if oauth::load_tokens(&self.paths).is_some() {
            let token = oauth::valid_access_token(&self.paths).await?;
            // Se registra antes de enviar: el eco de Pusher puede llegar primero.
            self.record_sent_message(message).await;
            return official::send_chat(&token, snap.channel_id, message).await;
        }

        let kind = if snap.bot_session.logged_in {
            SessionKind::Bot
        } else if snap.streamer_session.logged_in {
            SessionKind::Streamer
        } else {
            return Err(AppError::Kick(String::from("no active kick session for chat write")));
        };

        self.record_sent_message(message).await;
        let body = serde_json::json!({ "content": message, "type": "message" });
        let url = format!("https://kick.com/api/v2/messages/send/{}", snap.chatroom_id);
        self.authed_fetch(app, kind, "POST", &url, Some(body)).await?;
        Ok(())
    }

    pub async fn delete_message(&self, app: &AppHandle, message_id: &str) -> AppResult<()> {
        let snap = self.status().await;
        if snap.chatroom_id == 0 || message_id.trim().is_empty() {
            return Err(AppError::Kick(String::from("chatroom or message id missing")));
        }
        if oauth::load_tokens(&self.paths).is_some() {
            let token = oauth::valid_access_token(&self.paths).await?;
            return official::delete_message(&token, message_id).await;
        }
        let kind = self.moderation_session(&snap)?;
        let safe_id = encode_path_segment(message_id.trim());
        let url = format!(
            "https://kick.com/api/v2/chatrooms/{}/messages/{}",
            snap.chatroom_id, safe_id
        );
        self.authed_fetch(app, kind, "DELETE", &url, None).await?;
        Ok(())
    }

    // shortcut: ban/timeout siguen por la webview porque el endpoint oficial exige
    // `user_id` numérico y `/public/v1/users` no acepta slugs; migrar cuando
    // tengamos el id del usuario desde el evento de chat.
    pub async fn ban_or_timeout(
        &self,
        app: &AppHandle,
        username: &str,
        duration_minutes: Option<u64>,
        permanent: bool,
    ) -> AppResult<()> {
        let snap = self.status().await;
        let clean_slug = sanitize_channel_slug(&snap.channel_slug);
        if clean_slug.is_empty() || username.trim().is_empty() {
            return Err(AppError::Kick(String::from("channel slug or username missing")));
        }
        let kind = self.moderation_session(&snap)?;
        let url = format!("https://kick.com/api/v2/channels/{clean_slug}/bans");
        let body = if permanent {
            serde_json::json!({ "banned_username": username, "permanent": true })
        } else {
            serde_json::json!({
                "banned_username": username,
                "duration": duration_minutes.unwrap_or(5).max(1),
                "permanent": false
            })
        };
        self.authed_fetch(app, kind, "POST", &url, Some(body)).await?;
        Ok(())
    }

    fn moderation_session(&self, snap: &KickStatusSnapshot) -> AppResult<SessionKind> {
        if snap.streamer_session.logged_in {
            Ok(SessionKind::Streamer)
        } else if snap.bot_session.logged_in {
            Ok(SessionKind::Bot)
        } else {
            Err(AppError::Kick(String::from("no active kick session for moderation")))
        }
    }

    async fn authed_fetch(
        &self,
        app: &AppHandle,
        kind: SessionKind,
        method: &str,
        url: &str,
        body: Option<Value>,
    ) -> AppResult<Value> {
        let body_json = body
            .map(|b| serde_json::to_string(&b).unwrap_or_default())
            .unwrap_or_else(|| String::from("null"));
        let script = format!(
            r#"(async () => {{
                const xsrfCookie = document.cookie.split('; ').find(c => c.startsWith('XSRF-TOKEN=')) || '';
                const xsrf = xsrfCookie ? xsrfCookie.slice('XSRF-TOKEN='.length) : '';
                const headers = {{ 'Accept': 'application/json', 'Content-Type': 'application/json' }};
                if (xsrf) headers['X-XSRF-TOKEN'] = decodeURIComponent(xsrf);
                const opts = {{ method: {method_json}, credentials: 'include', headers }};
                const payload = {body_json};
                if (payload !== null) opts.body = JSON.stringify(payload);
                const res = await fetch({url_json}, opts);
                const text = await res.text();
                return {{ ok: res.ok, status: res.status, text }};
            }})()"#,
            method_json = serde_json::to_string(method).unwrap_or_default(),
            url_json = serde_json::to_string(url).unwrap_or_default(),
            body_json = body_json,
        );
        let val = self.eval_in_session(app, kind, &script).await?;
        if !val.get("ok").and_then(Value::as_bool).unwrap_or(false) {
            let status = val.get("status").and_then(Value::as_u64).unwrap_or(0);
            // 401/403 = la cookie de Kick venció. Marcar la sesión caída para que la UI
            // pida re-login en vez de mostrar un "403" críptico.
            if status == 401 || status == 403 {
                self.set_session_status(kind, SessionStatus::default()).await;
                let _ = app.emit("kickflip:status", &self.status().await);
                return Err(AppError::Kick(String::from(
                    "la sesión de Kick venció. Volvé a iniciar sesión desde Ajustes.",
                )));
            }
            return Err(AppError::Kick(format!("kick session request failed ({status})")));
        }
        Ok(val)
    }

    async fn eval_in_session(&self, app: &AppHandle, kind: SessionKind, expr: &str) -> AppResult<Value> {
        let _eval_guard = self.eval_lock(kind).lock().await;
        let label = kind.window_label();
        let mut created_hidden = false;
        let window = if let Some(existing) = app.get_webview_window(label) {
            existing
        } else {
            let target: url::Url = "https://kick.com"
                .parse()
                .map_err(|err| AppError::Window(format!("invalid url: {err}")))?;
            created_hidden = true;
            WebviewWindowBuilder::new(app, label, WebviewUrl::External(target))
                .visible(false)
                .focused(false)
                .skip_taskbar(true)
                .data_directory(kind.profile_dir(&self.paths))
                .build()
                .map_err(|err| AppError::Window(err.to_string()))?
        };

        if created_hidden {
            tokio::time::sleep(Duration::from_millis(1400)).await;
        }

        let (call_id, rx) = self.pending_calls.register().await;
        let js = format!(
            r#"(async () => {{
                if (document.readyState === 'loading') {{
                    await new Promise(r => window.addEventListener('DOMContentLoaded', r, {{ once: true }}));
                }}
                return await ({expr});
            }})()
              .then(res => window.__TAURI_INTERNALS__?.invoke('kick_bridge_callback', {{ callId: '{call_id}', ok: true, payload: res }}))
              .catch(err => window.__TAURI_INTERNALS__?.invoke('kick_bridge_callback', {{ callId: '{call_id}', ok: false, error: String(err) }}));"#
        );
        if let Err(err) = window.eval(&js) {
            self.pending_calls.remove(&call_id).await;
            return Err(AppError::Window(err.to_string()));
        }

        let outcome = tokio::time::timeout(Duration::from_secs(ACTION_TIMEOUT_SECS), rx).await;
        if outcome.is_err() {
            self.pending_calls.remove(&call_id).await;
        }

        match outcome {
            Ok(Ok(Ok(val))) => Ok(val),
            Ok(Ok(Err(msg))) => Err(AppError::Kick(msg)),
            _ => Err(AppError::Kick(String::from("kick session bridge timed out"))),
        }
    }
}

/// Un mensaje es propio si acabamos de mandar ese mismo texto o si lo mandó una
/// cuenta que nos pertenece (bot legacy o la autorizada por OAuth).
fn message_is_own(sent_text_matches: bool, sender_lower: &str, own_users: &[String]) -> bool {
    sent_text_matches
        || (!sender_lower.is_empty() && own_users.iter().any(|user| user == sender_lower))
}

fn encode_path_segment(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for b in raw.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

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

fn parse_realtime_pusher_config(body: &Value) -> Option<(String, String)> {
    let conns = body.get("data")?.get("connections")?.as_array()?;
    for conn in conns {
        if conn.get("provider").and_then(Value::as_str) != Some("pusher") {
            continue;
        }
        let creds = conn.get("credentials")?;
        let cluster = creds
            .get("cluster")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())?;
        let app_key = creds
            .get("app_key")
            .or_else(|| creds.get("appKey"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())?;
        return Some((cluster.to_string(), app_key.to_string()));
    }
    None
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
        .ok_or_else(|| AppError::Kick(format!("channel @{slug} not found")))?;
    let chatroom_id = body
        .get("chatroom")
        .and_then(|c| c.get("id"))
        .and_then(Value::as_u64)
        .ok_or_else(|| AppError::Kick(format!("chatroom not found for @{slug}")))?;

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
    fn parse_realtime_pusher_config_reads_cluster_and_key() {
        let json = serde_json::json!({
            "data": {
                "connections": [
                    {
                        "provider": "pusher",
                        "credentials": {
                            "app_key": "34bf7a0ff419a2a775b9",
                            "cluster": "us2"
                        }
                    }
                ]
            }
        });
        assert_eq!(
            parse_realtime_pusher_config(&json),
            Some((String::from("us2"), String::from("34bf7a0ff419a2a775b9")))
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
        let pusher = client.fetch_realtime_pusher_config(ch.channel_id).await;
        println!(
            "RESOLVED slug={} channel_id={} chatroom_id={} pusher={:?}",
            ch.slug, ch.channel_id, ch.chatroom_id, pusher
        );
        assert_eq!(ch.slug, "tomas-kj4");
        assert!(pusher.is_some());
    }
}
