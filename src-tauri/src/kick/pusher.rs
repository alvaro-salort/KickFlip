use crate::events::{ConnectionState, KickEvent};
use crate::kick::parser::{parse_kick_event, parse_pusher_frame};
use futures_util::{SinkExt, StreamExt};
use std::collections::{HashSet, VecDeque};
use std::time::{Duration, Instant};
use tokio::sync::mpsc;
use tokio::task::JoinHandle;
use tokio_tungstenite::connect_async;
use tokio_tungstenite::tungstenite::Message;

const MAX_SEEN_IDS: usize = 2000;
const PING_INTERVAL_SECS: u64 = 30;
const RX_TIMEOUT_SECS: u64 = 75;
const IO_TIMEOUT_SECS: u64 = 10;
const MAX_BACKOFF_SECS: u64 = 30;

pub struct PusherHandle {
    task: JoinHandle<()>,
}

impl PusherHandle {
    pub fn stop(self) {
        self.task.abort();
    }
}

impl Drop for PusherHandle {
    fn drop(&mut self) {
        self.task.abort();
    }
}

pub fn spawn_pusher_listener(
    cluster: String,
    app_key: String,
    channel_id: u64,
    chatroom_id: u64,
    event_tx: mpsc::Sender<KickEvent>,
    state_tx: mpsc::Sender<(ConnectionState, String)>,
) -> PusherHandle {
    let task = tokio::spawn(async move {
        let mut backoff_secs = 1u64;
        let mut dedup = BoundedDedup::new(MAX_SEEN_IDS);
        let url = format!(
            "wss://ws-{cluster}.pusher.com/app/{app_key}?protocol=7&client=js&version=8.4.0&flash=false"
        );

        loop {
            let _ = state_tx
                .send((ConnectionState::Connecting, String::new()))
                .await;

            let started = Instant::now();
            match run_single_connection(&url, channel_id, chatroom_id, &mut dedup, &event_tx, &state_tx).await {
                Ok(()) => {
                    backoff_secs = 1;
                }
                Err(err) => {
                    if started.elapsed() >= Duration::from_secs(20) {
                        backoff_secs = 1;
                    }
                    tracing::warn!(error = %err, backoff_secs, "pusher connection lost");
                    let _ = state_tx
                        .send((ConnectionState::Reconnecting, err))
                        .await;
                }
            }

            tokio::time::sleep(Duration::from_secs(backoff_secs)).await;
            backoff_secs = (backoff_secs * 2).min(MAX_BACKOFF_SECS);
        }
    });

    PusherHandle { task }
}

pub(crate) async fn run_single_connection(
    url: &str,
    channel_id: u64,
    chatroom_id: u64,
    dedup: &mut BoundedDedup,
    event_tx: &mpsc::Sender<KickEvent>,
    state_tx: &mpsc::Sender<(ConnectionState, String)>,
) -> Result<(), String> {
    let (stream, _) = tokio::time::timeout(Duration::from_secs(IO_TIMEOUT_SECS), connect_async(url))
        .await
        .map_err(|_| String::from("websocket connect timed out"))?
        .map_err(|err| format!("websocket connect failed: {err}"))?;
    let (mut write, mut read) = stream.split();

    let subscribe_channels = [
        format!("chatrooms.{chatroom_id}.v2"),
        format!("channel.{channel_id}"),
    ];
    for channel in subscribe_channels {
        let sub_msg = serde_json::json!({
            "event": "pusher:subscribe",
            "data": { "auth": "", "channel": channel }
        });
        tokio::time::timeout(
            Duration::from_secs(IO_TIMEOUT_SECS),
            write.send(Message::Text(sub_msg.to_string().into())),
        )
        .await
        .map_err(|_| String::from("subscribe send timed out"))?
        .map_err(|err| format!("subscribe send failed: {err}"))?;
    }

    let mut marked_connected = false;
    let mut ping_ticker = tokio::time::interval(Duration::from_secs(PING_INTERVAL_SECS));
    ping_ticker.tick().await;
    let mut last_rx = Instant::now();

    loop {
        tokio::select! {
            _ = ping_ticker.tick() => {
                if last_rx.elapsed() > Duration::from_secs(RX_TIMEOUT_SECS) {
                    return Err(String::from("pusher pong timeout"));
                }
                let ping = serde_json::json!({ "event": "pusher:ping", "data": {} });
                tokio::time::timeout(
                    Duration::from_secs(IO_TIMEOUT_SECS),
                    write.send(Message::Text(ping.to_string().into())),
                )
                .await
                .map_err(|_| String::from("ping timed out"))?
                .map_err(|err| format!("ping failed: {err}"))?;
            }
            incoming = read.next() => {
                match incoming {
                    Some(Ok(Message::Text(text))) => {
                        last_rx = Instant::now();
                        if let Some(env) = parse_pusher_frame(&text) {
                            if env.event == "pusher:error" {
                                return Err(format!("pusher error: {}", env.data));
                            }
                            if !marked_connected
                                && (env.event == "pusher:connection_established"
                                    || env.event == "pusher_internal:subscription_succeeded")
                            {
                                marked_connected = true;
                                let _ = state_tx
                                    .send((ConnectionState::Connected, String::new()))
                                    .await;
                            }
                            if let Some(ev) = parse_kick_event(&env.event, &env.data) {
                                if dedup.mark_seen(&ev.id) {
                                    // No bloquear el socket si el pipeline se traba: se pierde
                                    // el evento, no la conexión (el timeout de pong la mataría).
                                    if event_tx.try_send(ev).is_err() {
                                        tracing::warn!("event pipeline full, dropping event");
                                    }
                                }
                            }
                        }
                    }
                    Some(Ok(Message::Ping(_) | Message::Pong(_))) => {
                        last_rx = Instant::now();
                    }
                    Some(Ok(Message::Close(_))) | None => {
                        return Err(String::from("pusher closed connection"));
                    }
                    Some(Err(err)) => {
                        return Err(format!("pusher read error: {err}"));
                    }
                    _ => {}
                }
            }
        }
    }
}

pub(crate) struct BoundedDedup {
    cap: usize,
    order: VecDeque<String>,
    set: HashSet<String>,
}

impl BoundedDedup {
    pub(crate) fn new(cap: usize) -> Self {
        Self {
            cap: cap.max(16),
            order: VecDeque::new(),
            set: HashSet::new(),
        }
    }

    pub(crate) fn mark_seen(&mut self, id: &str) -> bool {
        if id.is_empty() {
            return true;
        }
        if self.set.contains(id) {
            return false;
        }
        while self.order.len() >= self.cap {
            if let Some(oldest) = self.order.pop_front() {
                self.set.remove(&oldest);
            }
        }
        self.order.push_back(id.to_string());
        self.set.insert(id.to_string());
        true
    }
}
