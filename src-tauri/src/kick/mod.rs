pub mod parser;
pub mod pusher;

use crate::config::{sanitize_channel_slug, AppPaths};
use crate::error::{AppError, AppResult};
use crate::events::{ConnectionState, KickEvent, KickStatusSnapshot, SessionStatus};
use chrono::{DateTime, Utc};
use pusher::{spawn_pusher_listener, PusherHandle};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindowBuilder};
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
}

pub struct KickClient {
    http: reqwest::Client,
    paths: AppPaths,
    status: Arc<RwLock<KickStatusSnapshot>>,
    pusher: Mutex<Option<PusherHandle>>,
    poll_task: Mutex<Option<JoinHandle<()>>>,
    state_forward_task: Mutex<Option<JoinHandle<()>>>,
    pub pending_calls: Arc<PendingBridgeCalls>,
}

impl KickClient {
    pub fn new(paths: AppPaths) -> Self {
        let http = reqwest::Client::builder()
            .user_agent("Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/134.0.0.0 Safari/537.36")
            .timeout(std::time::Duration::from_secs(12))
            .build()
            .unwrap_or_default();

        Self {
            http,
            paths,
            status: Arc::new(RwLock::new(KickStatusSnapshot::default())),
            pusher: Mutex::new(None),
            poll_task: Mutex::new(None),
            state_forward_task: Mutex::new(None),
            pending_calls: Arc::new(PendingBridgeCalls::default()),
        }
    }

    pub async fn status(&self) -> KickStatusSnapshot {
        self.status.read().await.clone()
    }

    pub async fn set_session_status(&self, kind: SessionKind, session: SessionStatus) {
        let mut guard = self.status.write().await;
        match kind {
            SessionKind::Streamer => guard.streamer_session = session,
            SessionKind::Bot => guard.bot_session = session,
        }
    }

    pub async fn disconnect(&self) -> KickStatusSnapshot {
        if let Some(handle) = self.pusher.lock().await.take() {
            handle.stop();
        }
        if let Some(handle) = self.poll_task.lock().await.take() {
            handle.abort();
        }
        if let Some(handle) = self.state_forward_task.lock().await.take() {
            handle.abort();
        }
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
        let slug = sanitize_channel_slug(raw_slug);
        if slug.is_empty() {
            return Err(AppError::InvalidInput(String::from("channel slug is empty")));
        }

        self.disconnect().await;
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

        let handle = spawn_pusher_listener(
            pusher_cluster.to_string(),
            pusher_key.to_string(),
            resolved.channel_id,
            resolved.chatroom_id,
            event_tx.clone(),
            state_tx,
        );
        *self.pusher.lock().await = Some(handle);

        let client_clone = Arc::clone(self);
        let slug_clone = slug.clone();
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
        if let Ok(channel) = self.fetch_channel_http(slug).await {
            return Ok(channel);
        }
        self.resolve_channel_via_webview(app, slug).await
    }

    async fn fetch_channel_http(&self, slug: &str) -> AppResult<ResolvedChannel> {
        let url = format!("https://kick.com/api/v2/channels/{slug}");
        let resp = self
            .http
            .get(&url)
            .header("Accept", "application/json")
            .send()
            .await?;
        if !resp.status().is_success() {
            return Err(AppError::Kick(format!("kick returned HTTP {}", resp.status())));
        }
        let body: Value = resp.json().await?;
        extract_resolved_channel(slug, &body)
    }

    async fn resolve_channel_via_webview(&self, app: &AppHandle, slug: &str) -> AppResult<ResolvedChannel> {
        let (call_id, rx) = self.pending_calls.register().await;
        let label = format!("kick-resolver-{}", &call_id[..8]);
        let target_url = format!("https://kick.com/api/v2/channels/{slug}")
            .parse()
            .map_err(|err| AppError::Kick(format!("invalid url: {err}")))?;

        let init_script = format!(
            r#"window.addEventListener('DOMContentLoaded', () => {{
                try {{
                    const raw = document.body?.innerText || '';
                    const parsed = JSON.parse(raw);
                    window.__TAURI_INTERNALS__?.invoke('kick_bridge_callback', {{ callId: '{call_id}', ok: true, payload: parsed }});
                }} catch (e) {{
                    window.__TAURI_INTERNALS__?.invoke('kick_bridge_callback', {{ callId: '{call_id}', ok: false, error: String(e) }});
                }}
            }});"#
        );

        let window = WebviewWindowBuilder::new(app, &label, WebviewUrl::External(target_url))
            .title("Kick Resolver")
            .visible(false)
            .initialization_script(&init_script)
            .build()
            .map_err(|err| AppError::Window(err.to_string()))?;

        let outcome = tokio::time::timeout(std::time::Duration::from_secs(RESOLVE_TIMEOUT_SECS), rx).await;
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
        }
        let dir = kind.profile_dir(&self.paths);
        if dir.exists() {
            let _ = tokio::fs::remove_dir_all(&dir).await;
            let _ = tokio::fs::create_dir_all(&dir).await;
        }
        self.set_session_status(kind, SessionStatus::default()).await;
        Ok(())
    }

    pub async fn send_chat_message(&self, app: &AppHandle, message: &str) -> AppResult<()> {
        let snap = self.status().await;
        if snap.chatroom_id == 0 {
            return Err(AppError::Kick(String::from("not connected to a chatroom")));
        }
        let kind = if snap.bot_session.logged_in {
            SessionKind::Bot
        } else if snap.streamer_session.logged_in {
            SessionKind::Streamer
        } else {
            return Err(AppError::Kick(String::from("no active kick session for chat write")));
        };

        let body = serde_json::json!({ "content": message, "type": "message" });
        let url = format!("https://kick.com/api/v2/messages/send/{}", snap.chatroom_id);
        self.authed_fetch(app, kind, "POST", &url, Some(body)).await?;
        Ok(())
    }

    pub async fn delete_message(&self, app: &AppHandle, message_id: &str) -> AppResult<()> {
        let snap = self.status().await;
        let kind = self.moderation_session(&snap)?;
        let url = format!(
            "https://kick.com/api/v2/chatrooms/{}/messages/{}",
            snap.chatroom_id, message_id
        );
        self.authed_fetch(app, kind, "DELETE", &url, None).await?;
        Ok(())
    }

    pub async fn ban_or_timeout(
        &self,
        app: &AppHandle,
        username: &str,
        duration_minutes: Option<u64>,
        permanent: bool,
    ) -> AppResult<()> {
        let snap = self.status().await;
        let kind = self.moderation_session(&snap)?;
        let url = format!("https://kick.com/api/v2/channels/{}/bans", snap.channel_slug);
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
                const xsrf = document.cookie.split('; ').find(c => c.startsWith('XSRF-TOKEN='))?.split('=')[1] || '';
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
            return Err(AppError::Kick(format!("kick session request failed ({status})")));
        }
        Ok(val)
    }

    async fn eval_in_session(&self, app: &AppHandle, kind: SessionKind, expr: &str) -> AppResult<Value> {
        let label = kind.window_label();
        let created_hidden;
        let window = if let Some(existing) = app.get_webview_window(label) {
            created_hidden = false;
            existing
        } else {
            let target: url::Url = "https://kick.com"
                .parse()
                .map_err(|err| AppError::Window(format!("invalid url: {err}")))?;
            created_hidden = true;
            WebviewWindowBuilder::new(app, label, WebviewUrl::External(target))
                .visible(false)
                .data_directory(kind.profile_dir(&self.paths))
                .build()
                .map_err(|err| AppError::Window(err.to_string()))?
        };

        if created_hidden {
            tokio::time::sleep(std::time::Duration::from_millis(1800)).await;
        }

        let (call_id, rx) = self.pending_calls.register().await;
        let js = format!(
            r#"Promise.resolve().then(() => ({expr}))
              .then(res => window.__TAURI_INTERNALS__?.invoke('kick_bridge_callback', {{ callId: '{call_id}', ok: true, payload: res }}))
              .catch(err => window.__TAURI_INTERNALS__?.invoke('kick_bridge_callback', {{ callId: '{call_id}', ok: false, error: String(err) }}));"#
        );
        window
            .eval(&js)
            .map_err(|err| AppError::Window(err.to_string()))?;

        let outcome = tokio::time::timeout(std::time::Duration::from_secs(ACTION_TIMEOUT_SECS), rx).await;
        if created_hidden {
            let _ = window.close();
        }

        match outcome {
            Ok(Ok(Ok(val))) => Ok(val),
            Ok(Ok(Err(msg))) => Err(AppError::Kick(msg)),
            _ => Err(AppError::Kick(String::from("kick session bridge timed out"))),
        }
    }
}

pub fn extract_resolved_channel(slug: &str, body: &Value) -> AppResult<ResolvedChannel> {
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
        .and_then(|raw| DateTime::parse_from_rfc3339(raw).ok())
        .map(|dt| dt.with_timezone(&Utc));
    let followers = body
        .get("followers_count")
        .or_else(|| body.get("followersCount"))
        .and_then(Value::as_u64)
        .unwrap_or(0);

    Ok(ResolvedChannel {
        slug: slug.to_string(),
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
            "followers_count": 4321,
            "chatroom": { "id": 55511 },
            "livestream": {
                "is_live": true,
                "viewer_count": 120,
                "session_title": "Rankeds y kickflips",
                "categories": [{ "name": "Just Chatting" }]
            }
        });
        let resolved = extract_resolved_channel("alvaro", &json).expect("resolved");
        assert_eq!(resolved.channel_id, 98765);
        assert_eq!(resolved.chatroom_id, 55511);
        assert!(resolved.is_live);
        assert_eq!(resolved.viewers, 120);
        assert_eq!(resolved.followers, 4321);
        assert_eq!(resolved.category, "Just Chatting");
    }
}
