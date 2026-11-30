//! Feed en vivo de Kick.
//!
//! Kick movió el chat de Pusher a Centrifugo en octubre de 2026. El feed nuevo
//! se negocia en `web.kick.com`, pide un token de invitado y publica los mismos
//! eventos que antes llegaban por Pusher. Este módulo mantiene la conexión, se
//! reconecta solo y sigue aceptando Pusher como respaldo si Kick lo vuelve a
//! ofrecer.

use super::pusher::{run_single_connection, BoundedDedup};
use super::KickClient;
use crate::events::{ConnectionState, KickEvent};
use crate::kick::parser::parse_kick_event;
use futures_util::{SinkExt, StreamExt};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tauri::AppHandle;
use tokio::sync::mpsc;
use tokio::task::JoinHandle;
use tokio_tungstenite::connect_async;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::http::HeaderValue;
use tokio_tungstenite::tungstenite::Message;

const KICK_ORIGIN: &str = "https://kick.com";
const MAX_SEEN_IDS: usize = 2000;
const IO_TIMEOUT_SECS: u64 = 12;
const CONNECT_TIMEOUT_SECS: u64 = 18;
const PING_FALLBACK_SECS: u64 = 25;
const TOKEN_REFRESH_SECS: u64 = 40 * 60;
const MAX_BACKOFF_SECS: u64 = 30;

#[derive(Debug, Clone)]
pub enum RealtimeConfig {
    Centrifugo { url: String, token: String },
    Pusher { cluster: String, app_key: String },
}

enum RunOutcome {
    Disconnected,
    Refresh,
}

pub struct RealtimeHandle {
    task: JoinHandle<()>,
}

impl RealtimeHandle {
    pub fn stop(self) {
        self.task.abort();
    }
}

impl Drop for RealtimeHandle {
    fn drop(&mut self) {
        self.task.abort();
    }
}

pub fn spawn_realtime_listener(
    kick: Arc<KickClient>,
    app: AppHandle,
    slug: String,
    channel_id: u64,
    chatroom_id: u64,
    event_tx: mpsc::Sender<KickEvent>,
    state_tx: mpsc::Sender<(ConnectionState, String)>,
) -> RealtimeHandle {
    let task = tokio::spawn(async move {
        let mut backoff_secs = 1u64;
        let mut dedup = BoundedDedup::new(MAX_SEEN_IDS);
        let mut config: Option<RealtimeConfig> = None;
        let mut config_age = Instant::now();

        loop {
            let _ = state_tx
                .send((ConnectionState::Connecting, String::new()))
                .await;

            if config.is_none() || config_age.elapsed() >= Duration::from_secs(TOKEN_REFRESH_SECS) {
                config = kick.realtime_config(&app, &slug, channel_id).await;
                config_age = Instant::now();
            }

            let started = Instant::now();
            let outcome = match config.clone() {
                Some(RealtimeConfig::Centrifugo { url, token }) => {
                    run_centrifugo_single(
                        &url,
                        &token,
                        channel_id,
                        chatroom_id,
                        &mut dedup,
                        &event_tx,
                        &state_tx,
                    )
                    .await
                }
                Some(RealtimeConfig::Pusher { cluster, app_key }) => {
                    let pusher_url = format!(
                        "wss://ws-{cluster}.pusher.com/app/{app_key}?protocol=7&client=js&version=8.4.0&flash=false"
                    );
                    run_single_connection(
                        &pusher_url,
                        channel_id,
                        chatroom_id,
                        &mut dedup,
                        &event_tx,
                        &state_tx,
                    )
                    .await
                    .map(|()| RunOutcome::Disconnected)
                }
                None => {
                    let message = String::from(
                        "Kick no entregó una conexión en vivo. Reintentando…",
                    );
                    tracing::warn!("{message}");
                    let _ = state_tx
                        .send((ConnectionState::Reconnecting, message))
                        .await;
                    tokio::time::sleep(Duration::from_secs(15)).await;
                    continue;
                }
            };

            match outcome {
                Ok(RunOutcome::Refresh) => {
                    config = None;
                    backoff_secs = 1;
                }
                Ok(RunOutcome::Disconnected) => {
                    backoff_secs = 1;
                    if started.elapsed() < Duration::from_secs(20) {
                        let _ = state_tx
                            .send((
                                ConnectionState::Reconnecting,
                                String::from("El feed en vivo se cerró."),
                            ))
                            .await;
                    }
                }
                Err(err) => {
                    if started.elapsed() >= Duration::from_secs(20) {
                        backoff_secs = 1;
                    }
                    if started.elapsed() < Duration::from_secs(5) {
                        // Token vencido o rechazado: pedir una conexión nueva.
                        config = None;
                    }
                    tracing::warn!(error = %err, backoff_secs, "realtime connection lost");
                    let _ = state_tx
                        .send((ConnectionState::Reconnecting, err))
                        .await;
                }
            }

            tokio::time::sleep(Duration::from_secs(backoff_secs)).await;
            backoff_secs = (backoff_secs * 2).min(MAX_BACKOFF_SECS);
        }
    });

    RealtimeHandle { task }
}

async fn run_centrifugo_single(
    url: &str,
    token: &str,
    channel_id: u64,
    chatroom_id: u64,
    dedup: &mut BoundedDedup,
    event_tx: &mpsc::Sender<KickEvent>,
    state_tx: &mpsc::Sender<(ConnectionState, String)>,
) -> Result<RunOutcome, String> {
    let mut request = url
        .into_client_request()
        .map_err(|err| format!("websocket request failed: {err}"))?;
    request
        .headers_mut()
        .insert("Origin", HeaderValue::from_static(KICK_ORIGIN));
    request.headers_mut().insert(
        "User-Agent",
        HeaderValue::from_static(
            "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/134.0.0.0 Safari/537.36",
        ),
    );

    let (stream, _) = tokio::time::timeout(
        Duration::from_secs(CONNECT_TIMEOUT_SECS),
        connect_async(request),
    )
    .await
    .map_err(|_| String::from("Centrifugo connect timed out"))?
    .map_err(|err| format!("Centrifugo connect failed: {err}"))?;

    let (mut write, mut read) = stream.split();

    let connect_frame = json!({
        "id": 1,
        "connect": { "token": token, "name": "js" }
    });
    tokio::time::timeout(
        Duration::from_secs(IO_TIMEOUT_SECS),
        write.send(Message::Text(connect_frame.to_string().into())),
    )
    .await
    .map_err(|_| String::from("Centrifugo connect send timed out"))?
    .map_err(|err| format!("Centrifugo connect send failed: {err}"))?;

    let primary_feed = format!("chatrooms.{chatroom_id}.v2");
    let feeds = [
        primary_feed.clone(),
        format!("chatrooms.{chatroom_id}"),
        format!("chatroom_{chatroom_id}"),
        format!("channel.{channel_id}"),
        format!("channel_{channel_id}"),
    ];

    let mut next_id = 2u64;
    let mut pending_subscriptions: HashMap<u64, String> = HashMap::new();
    let mut connected = false;
    let mut primary_subscribed = false;
    let primary_deadline = Instant::now() + Duration::from_secs(15);
    let mut ping_secs = PING_FALLBACK_SECS;
    let mut last_rx = Instant::now();
    let mut refresh_at = Instant::now() + Duration::from_secs(TOKEN_REFRESH_SECS);
    let mut ticker = tokio::time::interval(Duration::from_secs(5));
    ticker.tick().await;

    loop {
        tokio::select! {
            _ = ticker.tick() => {
                if !primary_subscribed && Instant::now() >= primary_deadline {
                    return Err(String::from("Centrifugo no confirmó el chat principal"));
                }
                if last_rx.elapsed() > Duration::from_secs(ping_secs.saturating_mul(3).max(60)) {
                    return Err(String::from("Centrifugo dejó de responder"));
                }
                if Instant::now() >= refresh_at {
                    return Ok(RunOutcome::Refresh);
                }
            }
            incoming = read.next() => {
                match incoming {
                    Some(Ok(Message::Text(text))) => {
                        last_rx = Instant::now();
                        let raw = text.as_str();
                        if raw.trim() == "{}" {
                            let _ = tokio::time::timeout(
                                Duration::from_secs(IO_TIMEOUT_SECS),
                                write.send(Message::Text("{}".into())),
                            )
                            .await;
                            continue;
                        }
                        for line in raw.lines().map(str::trim).filter(|line| !line.is_empty()) {
                        if line == "{}" {
                            let _ = tokio::time::timeout(
                                Duration::from_secs(IO_TIMEOUT_SECS),
                                write.send(Message::Text("{}".into())),
                            )
                            .await;
                            continue;
                        }
                        let Ok(message) = serde_json::from_str::<Value>(line) else {
                            continue;
                        };
                        // Centrifugo v5 manda {"ping":{}} y espera {"pong":{}}.
                        if message.get("ping").is_some() {
                            let pong = json!({ "pong": {} }).to_string();
                            let _ = tokio::time::timeout(
                                Duration::from_secs(IO_TIMEOUT_SECS),
                                write.send(Message::Text(pong.into())),
                            )
                            .await;
                            continue;
                        }
                        if let Some(err) = message.get("error") {
                            let code = err.get("code").and_then(Value::as_u64).unwrap_or(0);
                            if code == 109 {
                                return Ok(RunOutcome::Refresh);
                            }
                            let rejected = message
                                .get("id")
                                .and_then(Value::as_u64)
                                .and_then(|id| pending_subscriptions.remove(&id));
                            if rejected.as_deref() == Some(primary_feed.as_str()) {
                                return Err(format!("Centrifugo rechazó el chat principal: {err}"));
                            }
                            // Un canal secundario que Kick no expone no debe
                            // tumbar el chat ni las alertas.
                            tracing::warn!(feed = ?rejected, error = %err, "Centrifugo ignoró una suscripción secundaria");
                            continue;
                        }
                        if let Some(connect) = message.get("connect") {
                            ping_secs = connect
                                .get("ping")
                                .and_then(Value::as_u64)
                                .unwrap_or(PING_FALLBACK_SECS)
                                .max(1);
                            if let Some(ttl) = connect.get("ttl").and_then(Value::as_u64) {
                                let until_refresh = ttl.saturating_sub(60).max(60);
                                refresh_at = Instant::now() + Duration::from_secs(until_refresh);
                            }
                            for feed in &feeds {
                                let frame = json!({
                                    "id": next_id,
                                    "subscribe": { "channel": feed }
                                });
                                pending_subscriptions.insert(next_id, feed.clone());
                                next_id += 1;
                                tokio::time::timeout(
                                    Duration::from_secs(IO_TIMEOUT_SECS),
                                    write.send(Message::Text(frame.to_string().into())),
                                )
                                .await
                                .map_err(|_| String::from("Centrifugo subscribe send timed out"))?
                                .map_err(|err| format!("Centrifugo subscribe send failed: {err}"))?;
                            }
                            continue;
                        }
                        if message.get("subscribe").is_some() {
                            let subscribed = message
                                .get("id")
                                .and_then(Value::as_u64)
                                .and_then(|id| pending_subscriptions.remove(&id));
                            if subscribed.as_deref() == Some(primary_feed.as_str()) {
                                primary_subscribed = true;
                            }
                            if !connected && (primary_subscribed || subscribed.is_none()) {
                                connected = true;
                                let _ = state_tx
                                    .send((ConnectionState::Connected, String::new()))
                                    .await;
                            }
                            continue;
                        }
                        if let Some(push) = message.get("push") {
                            if let Some(disconnect) = push.get("disconnect") {
                                let code = disconnect
                                    .get("code")
                                    .and_then(Value::as_u64)
                                    .unwrap_or(0);
                                if (3000..=3499).contains(&code) || (4000..=4499).contains(&code) {
                                    return Ok(RunOutcome::Refresh);
                                }
                                return Err(format!("Centrifugo cerró la conexión ({code})"));
                            }
                            if let Some(publication) = push.get("pub") {
                                if let Some(event) = parse_publication(publication) {
                                    if dedup.mark_seen(&event.id) && event_tx.try_send(event).is_err() {
                                        tracing::warn!("event pipeline full, dropping realtime event");
                                    }
                                }
                            }
                        }
                        }
                    }
                    Some(Ok(Message::Ping(_) | Message::Pong(_))) => {
                        last_rx = Instant::now();
                    }
                    Some(Ok(Message::Close(frame))) => {
                        let code: u16 = frame.map(|f| f.code.into()).unwrap_or(0);
                        if (3000..=3499).contains(&code) || (4000..=4499).contains(&code) {
                            return Ok(RunOutcome::Refresh);
                        }
                        return Err(format!("Centrifugo closed connection ({code})"));
                    }
                    None => {
                        return Err(String::from("Centrifugo closed connection"));
                    }
                    Some(Err(err)) => {
                        return Err(format!("Centrifugo read error: {err}"));
                    }
                    _ => {}
                }
            }
        }
    }
}

fn parse_publication(publication: &Value) -> Option<KickEvent> {
    let data = match publication.get("data")? {
        Value::String(raw) => serde_json::from_str::<Value>(raw).ok()?,
        value => value.clone(),
    };
    let event_name = data.get("event")?.as_str()?;
    let payload = match data.get("data") {
        Some(Value::String(raw)) => serde_json::from_str(raw).unwrap_or(Value::String(raw.clone())),
        Some(value) => value.clone(),
        None => Value::Null,
    };
    parse_kick_event(event_name, &payload)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::AppPaths;
    use crate::events::EventKind;
    use tokio::sync::mpsc;

    #[test]
    fn parses_centrifugo_chat_publication() {
        let publication = json!({
            "data": {
                "event": "App\\Events\\ChatMessageEvent",
                "data": "{\"id\":\"m1\",\"content\":\"!hola\",\"sender\":{\"id\":7,\"username\":\"viewer\"}}"
            }
        });
        let event = parse_publication(&publication).expect("event");
        assert_eq!(event.kind, EventKind::Chat);
        assert_eq!(event.message, "!hola");
        assert_eq!(event.user.username, "viewer");
    }

    #[test]
    fn parses_centrifugo_follow_publication() {
        let publication = json!({
            "data": {
                "event": "App\\Events\\FollowersUpdated",
                "data": {
                    "followed": true,
                    "username": "nuevo",
                    "followersCount": 42
                }
            }
        });
        let event = parse_publication(&publication).expect("event");
        assert_eq!(event.kind, EventKind::Follow);
        assert_eq!(event.amount, 42);
        assert_eq!(event.user.username, "nuevo");
    }

    #[test]
    fn parses_centrifugo_string_publication() {
        let publication = json!({
            "data": "{\"event\":\"App\\\\Events\\\\ChatMessageEvent\",\"data\":\"{\\\"id\\\":\\\"m2\\\",\\\"content\\\":\\\"hola\\\",\\\"sender\\\":{\\\"id\\\":9,\\\"username\\\":\\\"viewer2\\\"}}\"}"
        });
        let event = parse_publication(&publication).expect("event");
        assert_eq!(event.kind, EventKind::Chat);
        assert_eq!(event.message, "hola");
        assert_eq!(event.user.username, "viewer2");
    }

    #[ignore]
    #[tokio::test]
    async fn live_centrifugo_receives_chat() {
        let dir = tempfile::tempdir().expect("tempdir");
        let paths = AppPaths::from_root(dir.path()).expect("paths");
        let client = KickClient::new(paths);
        let channel = client
            .fetch_channel_http("absi")
            .await
            .expect("resolve absi");
        let Some(RealtimeConfig::Centrifugo { url, token }) =
            client.negotiate_realtime_http(channel.channel_id).await
        else {
            panic!("Kick no ofreció Centrifugo");
        };
        let (event_tx, mut event_rx) = mpsc::channel(64);
        let (state_tx, mut state_rx) = mpsc::channel(8);
        let chatroom_id = channel.chatroom_id;
        let channel_id = channel.channel_id;
        let task = tokio::spawn(async move {
            let mut dedup = BoundedDedup::new(MAX_SEEN_IDS);
            let _ = run_centrifugo_single(
                &url,
                &token,
                channel_id,
                chatroom_id,
                &mut dedup,
                &event_tx,
                &state_tx,
            )
            .await;
        });
        let mut saw_chat = false;
        let deadline = tokio::time::Instant::now() + Duration::from_secs(90);
        while tokio::time::Instant::now() < deadline {
            match tokio::time::timeout(Duration::from_secs(5), event_rx.recv()).await {
                Ok(Some(event)) if event.kind == EventKind::Chat => {
                    saw_chat = true;
                    break;
                }
                Ok(Some(_)) => {}
                Ok(None) => break,
                Err(_) => {
                    let state = state_rx.try_recv();
                    if let Ok((ConnectionState::Reconnecting, error)) = state {
                        panic!("realtime se cayó: {error}");
                    }
                }
            }
        }
        task.abort();
        assert!(saw_chat, "no llegó ningún mensaje de chat en 90s");
    }
}
