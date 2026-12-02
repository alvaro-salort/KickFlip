use crate::config::{AppConfig, OverlaysConfig};
use crate::error::{AppError, AppResult};
use crate::events::LabelSnapshot;
use axum::body::{Body, Bytes};
use axum::extract::ws::{Message, WebSocket};
use axum::extract::{Path as AxumPath, Query, State, WebSocketUpgrade};
use axum::http::{header, HeaderMap, StatusCode};
use axum::response::{Html, IntoResponse, Response};
use axum::routing::get;
use axum::Router;
use futures_util::{stream, SinkExt, StreamExt};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, VecDeque};
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::io::{AsyncReadExt, AsyncSeekExt};
use tokio::net::TcpListener;
use tokio::sync::{broadcast, RwLock};
use tokio::task::JoinHandle;

const MAX_PORT_TRIES: u16 = 20;
// Tiene que superar el máximo de max_queue_size (50 en la UI de TTS) o los audios
// se desalojan antes de que el overlay los pida y el TTS se pierde en silencio.
const MAX_TTS_AUDIO_ITEMS: usize = 64;
const WS_CHANNEL_CAP: usize = 256;
// Si no hay ningún overlay de alertas conectado, el TTS se guarda acá y se
// entrega al primero que se conecte. Sin esto, cada línea se pierde.
const MAX_PENDING_TTS: usize = 8;
const PENDING_TTS_MAX_AGE: Duration = Duration::from_secs(30);

static NEXT_CLIENT_ID: AtomicU64 = AtomicU64::new(1);

/// Clientes vivos por widget. Sirve para saber si hay dos overlays de alertas
/// conectados (la causa clásica de audio duplicado) y para elegir uno solo que
/// reproduzca el TTS.
#[derive(Default)]
pub struct ClientRegistry {
    order: VecDeque<(u64, String)>,
    /// Cliente que reproduce el TTS: se prefiere el overlay de chat (suele
    /// estar siempre visible) y, si no hay, el de alertas.
    primary_tts: Option<u64>,
}

impl ClientRegistry {
    fn register(&mut self, id: u64, widget: &str) {
        self.order.push_back((id, widget.to_string()));
        self.promote(id, widget);
    }

    /// Elige quién reproduce el TTS. Se puede volver a llamar cuando un cliente
    /// que había quedado relegado vuelve a responder.
    fn promote(&mut self, id: u64, widget: &str) {
        let current = self.primary_tts.and_then(|primary| self.widget_of(primary));
        let should_take = match (widget, current) {
            // Ya hay un chat reproduciendo: no se lo sacamos a menos que se caiga.
            ("chat", Some("chat")) => false,
            // El chat manda sobre alertas.
            ("chat", _) => true,
            // Alertas solo si no hay nadie reproduciendo.
            ("alerts", None) => true,
            _ => false,
        };
        if should_take {
            self.primary_tts = Some(id);
        }
    }

    fn widget_of(&self, id: u64) -> Option<&str> {
        self.order
            .iter()
            .find(|(client, _)| *client == id)
            .map(|(_, widget)| widget.as_str())
    }

    fn unregister(&mut self, id: u64) {
        self.order.retain(|(client, _)| *client != id);
        if self.primary_tts == Some(id) {
            self.pick_primary();
        }
    }

    fn pick_primary(&mut self) {
        self.primary_tts = self
            .order
            .iter()
            .find(|(_, widget)| widget == "chat")
            .map(|(client, _)| *client)
            .or_else(|| {
                self.order
                    .iter()
                    .find(|(_, widget)| widget == "alerts")
                    .map(|(client, _)| *client)
            });
    }

    fn count(&self, widget: &str) -> usize {
        self.order
            .iter()
            .filter(|(_, w)| w == widget)
            .count()
    }

    fn is_primary_tts(&self, id: u64) -> bool {
        self.primary_tts == Some(id)
    }

    fn has_primary(&self) -> bool {
        self.primary_tts.is_some()
    }

    /// Un primario que dejó de responder no debe seguir recibiendo el TTS.
    fn demote(&mut self, id: u64) {
        if self.primary_tts == Some(id) {
            self.primary_tts = self
                .order
                .iter()
                .find(|(client, widget)| *client != id && widget == "chat")
                .map(|(client, _)| *client)
                .or_else(|| {
                    self.order
                        .iter()
                        .find(|(client, widget)| *client != id && widget == "alerts")
                        .map(|(client, _)| *client)
                });
        }
    }

    fn counts(&self) -> HashMap<String, usize> {
        let mut out = HashMap::new();
        for (_, widget) in &self.order {
            *out.entry(widget.clone()).or_insert(0) += 1;
        }
        out
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct NowPlayingState {
    pub active: bool,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub source: String,
    pub requested_by: String,
    pub is_playing: bool,
    pub has_cover: bool,
    pub duration_secs: u64,
    pub cover_url: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct HelloSnapshot {
    #[serde(rename = "type")]
    msg_type: &'static str,
    overlays: OverlaysConfig,
    labels: LabelSnapshot,
    now_playing: NowPlayingState,
    alerts_paused: bool,
}

pub type CoverImage = (String, Vec<u8>);

#[derive(Clone)]
pub struct BroadcastMsg {
    pub widget: Option<&'static str>,
    pub text: String,
    /// Solo se entrega al cliente de alertas elegido como primario.
    pub only_primary: bool,
}

#[derive(Clone)]
pub struct OverlayState {
    pub token: Arc<RwLock<String>>,
    pub overlays_dir: PathBuf,
    pub sounds_dir: PathBuf,
    pub media_dir: PathBuf,
    pub tx: broadcast::Sender<BroadcastMsg>,
    pub overlays_cfg: Arc<RwLock<OverlaysConfig>>,
    pub labels: Arc<RwLock<LabelSnapshot>>,
    pub now_playing: Arc<RwLock<NowPlayingState>>,
    pub cover_bytes: Arc<RwLock<Option<CoverImage>>>,
    pub tts_audio: Arc<RwLock<TtsAudioStore>>,
    pub clients: Arc<RwLock<ClientRegistry>>,
    pub pending_tts: Arc<RwLock<VecDeque<(Instant, String)>>>,
}

#[derive(Default)]
pub struct TtsAudioStore {
    order: VecDeque<String>,
    map: HashMap<String, Vec<u8>>,
}

impl TtsAudioStore {
    pub fn insert(&mut self, id: String, bytes: Vec<u8>) {
        if let std::collections::hash_map::Entry::Occupied(mut entry) = self.map.entry(id.clone()) {
            entry.insert(bytes);
            return;
        }
        while self.order.len() >= MAX_TTS_AUDIO_ITEMS {
            if let Some(oldest) = self.order.pop_front() {
                self.map.remove(&oldest);
            }
        }
        self.order.push_back(id.clone());
        self.map.insert(id, bytes);
    }

    pub fn get(&self, id: &str) -> Option<&[u8]> {
        self.map.get(id).map(Vec::as_slice)
    }
}

pub struct OverlayServer {
    port: u16,
    state: OverlayState,
    task: Option<JoinHandle<()>>,
}

#[derive(Deserialize)]
struct TokenQuery {
    token: Option<String>,
    widget: Option<String>,
    preview: Option<String>,
}

impl OverlayServer {
    pub async fn start(
        config: &AppConfig,
        overlays_dir: PathBuf,
        sounds_dir: PathBuf,
        media_dir: PathBuf,
    ) -> AppResult<Self> {
        let (tx, _) = broadcast::channel(WS_CHANNEL_CAP);
        let state = OverlayState {
            token: Arc::new(RwLock::new(config.overlay_token.clone())),
            overlays_dir,
            sounds_dir,
            media_dir,
            tx,
            overlays_cfg: Arc::new(RwLock::new(config.overlays.clone())),
            labels: Arc::new(RwLock::new(LabelSnapshot::default())),
            now_playing: Arc::new(RwLock::new(NowPlayingState::default())),
            cover_bytes: Arc::new(RwLock::new(None)),
            tts_audio: Arc::new(RwLock::new(TtsAudioStore::default())),
            clients: Arc::new(RwLock::new(ClientRegistry::default())),
            pending_tts: Arc::new(RwLock::new(VecDeque::new())),
        };

        let mut bound = None;
        for offset in 0..MAX_PORT_TRIES {
            let candidate = config.overlay_port.saturating_add(offset);
            let addr = SocketAddr::from(([127, 0, 0, 1], candidate));
            if let Ok(listener) = TcpListener::bind(addr).await {
                bound = Some((candidate, listener));
                break;
            }
        }

        let (port, listener) = bound
            .ok_or_else(|| AppError::Config(String::from("no available port for overlay server")))?;

        let router = build_router(state.clone());
        let task = tokio::spawn(async move {
            if let Err(err) = axum::serve(listener, router).await {
                tracing::error!(error = %err, "overlay server stopped");
            }
        });

        tracing::info!(port, "overlay server listening");
        Ok(Self {
            port,
            state,
            task: Some(task),
        })
    }

    pub fn port(&self) -> u16 {
        self.port
    }

    pub async fn token(&self) -> String {
        self.state.token.read().await.clone()
    }

    pub async fn sync_token(&self, token: String) {
        let mut guard = self.state.token.write().await;
        *guard = token;
    }

    pub fn broadcast_json<T: Serialize>(&self, payload: &T) {
        if let Ok(text) = serde_json::to_string(payload) {
            let _ = self.state.tx.send(BroadcastMsg {
                widget: None,
                text,
                only_primary: false,
            });
        }
    }

    pub fn broadcast_to<T: Serialize>(&self, widget: &'static str, payload: &T) {
        if let Ok(text) = serde_json::to_string(payload) {
            let _ = self.state.tx.send(BroadcastMsg {
                widget: Some(widget),
                text,
                only_primary: false,
            });
        }
    }

    /// El TTS va a un solo cliente (chat si está abierto, si no alertas). Con
    /// dos fuentes iguales en OBS, antes sonaba dos veces.
    pub async fn broadcast_tts<T: Serialize>(&self, payload: &T) {
        let Ok(text) = serde_json::to_string(payload) else {
            return;
        };
        if !self.state.clients.read().await.has_primary() {
            let mut pending = self.state.pending_tts.write().await;
            let now = Instant::now();
            pending.retain(|(at, _)| now.duration_since(*at) < PENDING_TTS_MAX_AGE);
            while pending.len() >= MAX_PENDING_TTS {
                pending.pop_front();
            }
            pending.push_back((now, text));
            return;
        }
        let _ = self.state.tx.send(BroadcastMsg {
            widget: None,
            text,
            only_primary: true,
        });
    }

    /// Saltar / limpiar la cola de TTS en el cliente que reproduce.
    pub fn broadcast_tts_control<T: Serialize>(&self, payload: &T) {
        if let Ok(text) = serde_json::to_string(payload) {
            let _ = self.state.tx.send(BroadcastMsg {
                widget: None,
                text,
                only_primary: true,
            });
        }
    }

    pub async fn has_tts_client(&self) -> bool {
        self.state.clients.read().await.has_primary()
    }

    pub async fn client_counts(&self) -> HashMap<String, usize> {
        self.state.clients.read().await.counts()
    }

    pub async fn alerts_duplicate(&self) -> bool {
        self.state.clients.read().await.count("alerts") > 1
    }

    pub async fn sync_config(&self, overlays: OverlaysConfig) {
        {
            let mut guard = self.state.overlays_cfg.write().await;
            *guard = overlays.clone();
        }
        self.broadcast_json(&serde_json::json!({
            "type": "config",
            "overlays": overlays,
        }));
    }

    pub async fn sync_labels(&self, labels: LabelSnapshot) {
        {
            let mut guard = self.state.labels.write().await;
            *guard = labels.clone();
        }
        self.broadcast_to(
            "labels",
            &serde_json::json!({
                "type": "labels",
                "labels": labels,
            }),
        );
    }

    pub async fn sync_now_playing(
        &self,
        now_playing: NowPlayingState,
        cover: Option<(String, Vec<u8>)>,
    ) {
        {
            let mut cover_guard = self.state.cover_bytes.write().await;
            *cover_guard = cover;
        }
        {
            let mut np_guard = self.state.now_playing.write().await;
            *np_guard = now_playing.clone();
        }
        self.broadcast_to(
            "nowplaying",
            &serde_json::json!({
                "type": "nowPlaying",
                "nowPlaying": now_playing,
            }),
        );
    }

    pub async fn store_tts_audio(&self, id: String, bytes: Vec<u8>) -> String {
        {
            let mut guard = self.state.tts_audio.write().await;
            guard.insert(id.clone(), bytes);
        }
        let tok = self.token().await;
        format!("http://127.0.0.1:{}/api/tts/{}?token={}", self.port, id, tok)
    }

    pub fn shutdown(&mut self) {
        if let Some(handle) = self.task.take() {
            handle.abort();
        }
    }
}

impl Drop for OverlayServer {
    fn drop(&mut self) {
        self.shutdown();
    }
}

pub fn build_router(state: OverlayState) -> Router {
    // Sin CORS: los overlays se sirven desde este mismo origen (OBS y el iframe
    // de preview), así que nadie necesita acceso cross-origin. El token sigue
    // siendo la autenticación.
    Router::new()
        .route("/health", get(health_handler))
        .route("/ws", get(ws_handler))
        .route("/alerts", get(serve_alerts_html))
        .route("/chat", get(serve_chat_html))
        .route("/goals", get(serve_goals_html))
        .route("/labels", get(serve_labels_html))
        .route("/nowplaying", get(serve_nowplaying_html))
        .route("/brb", get(serve_brb_html))
        .route("/assets/{file}", get(serve_overlay_asset))
        .route("/sounds/{file}", get(serve_sound_file))
        .route("/media/{file}", get(serve_media_file))
        .route("/api/tts/{id}", get(serve_tts_audio))
        .route("/api/music/cover", get(serve_music_cover))
        .with_state(state)
}

fn token_matches(expected: &str, received: Option<&str>) -> bool {
    let Some(got) = received else {
        return false;
    };
    let left = expected.as_bytes();
    let right = got.as_bytes();
    if left.is_empty() || left.len() != right.len() {
        return false;
    }
    let mut diff = 0u8;
    for (a, b) in left.iter().zip(right.iter()) {
        diff |= a ^ b;
    }
    diff == 0
}

async fn authorize(state: &OverlayState, query: &TokenQuery) -> Result<(), StatusCode> {
    let expected = state.token.read().await;
    if token_matches(&expected, query.token.as_deref()) {
        Ok(())
    } else {
        Err(StatusCode::UNAUTHORIZED)
    }
}

async fn health_handler() -> impl IntoResponse {
    (StatusCode::OK, "ok")
}

async fn ws_handler(
    ws: WebSocketUpgrade,
    Query(query): Query<TokenQuery>,
    State(state): State<OverlayState>,
) -> Response {
    if let Err(code) = authorize(&state, &query).await {
        return code.into_response();
    }
    let widget = query.widget;
    // Un preview (iframe de la app o ventana externa) nunca cuenta como overlay
    // vivo: si no, el TTS elegiría al preview, que no reproduce nada.
    let live = query.preview.as_deref() != Some("1");
    ws.on_upgrade(move |socket| handle_ws_client(socket, state, widget, live))
}

async fn handle_ws_client(
    socket: WebSocket,
    state: OverlayState,
    widget: Option<String>,
    live: bool,
) {
    let (mut sender, mut receiver) = socket.split();
    let conn_id = NEXT_CLIENT_ID.fetch_add(1, Ordering::Relaxed);
    let hello = {
        let overlays = state.overlays_cfg.read().await.clone();
        let labels = state.labels.read().await.clone();
        let now_playing = state.now_playing.read().await.clone();
        HelloSnapshot {
            msg_type: "hello",
            alerts_paused: overlays.alerts_paused,
            overlays,
            labels,
            now_playing,
        }
    };

    if let Ok(text) = serde_json::to_string(&hello) {
        if sender.send(Message::Text(text.into())).await.is_err() {
            return;
        }
    }

    if let Some(kind) = widget.as_deref() {
        if live {
            state.clients.write().await.register(conn_id, kind);
            // El cliente que queda a cargo del TTS recibe lo que se acumuló
            // mientras no había ningún overlay conectado.
            if state.clients.read().await.is_primary_tts(conn_id) {
                let pending: Vec<String> = {
                    let mut guard = state.pending_tts.write().await;
                    let now = Instant::now();
                    guard.retain(|(at, _)| now.duration_since(*at) < PENDING_TTS_MAX_AGE);
                    guard.drain(..).map(|(_, text)| text).collect()
                };
                for text in pending {
                    if sender.send(Message::Text(text.into())).await.is_err() {
                        break;
                    }
                }
            }
        }
    }

    let mut rx = state.tx.subscribe();
    let mut ping_interval = tokio::time::interval(std::time::Duration::from_secs(25));
    let mut last_client_seen = Instant::now();

    loop {
        tokio::select! {
            _ = ping_interval.tick() => {
                // Si el primario dejó de responder (escena oculta), el TTS pasa
                // al siguiente cliente de alertas antes de matar la conexión.
                if last_client_seen.elapsed() > Duration::from_secs(50) {
                    state.clients.write().await.demote(conn_id);
                }
                // OBS suspende el browser source de las escenas ocultas: sin señal del cliente
                // en 75s la conexión está zombi. Al cerrarla, common.js reconecta y resincroniza.
                if last_client_seen.elapsed() > Duration::from_secs(75) {
                    break;
                }
                if sender.send(Message::Ping(Vec::new().into())).await.is_err() {
                    break;
                }
            }
            msg = rx.recv() => {
                match msg {
                    Ok(msg) => {
                        if let Some(target_widget) = msg.widget {
                            if widget.as_deref() != Some(target_widget) {
                                continue;
                            }
                        }
                        if msg.only_primary
                            && (!live || !state.clients.read().await.is_primary_tts(conn_id))
                        {
                            continue;
                        }
                        if sender.send(Message::Text(msg.text.into())).await.is_err() {
                            break;
                        }
                    }
                    Err(broadcast::error::RecvError::Lagged(_)) => {
                        // Re-sync current snapshot when an OBS client lags behind a chat burst
                        let hello = {
                            let overlays = state.overlays_cfg.read().await.clone();
                            let labels = state.labels.read().await.clone();
                            let now_playing = state.now_playing.read().await.clone();
                            HelloSnapshot {
                                msg_type: "hello",
                                alerts_paused: overlays.alerts_paused,
                                overlays,
                                labels,
                                now_playing,
                            }
                        };
                        if let Ok(text) = serde_json::to_string(&hello) {
                            if sender.send(Message::Text(text.into())).await.is_err() {
                                break;
                            }
                        }
                        continue;
                    }
                    Err(broadcast::error::RecvError::Closed) => break,
                }
            }
            incoming = receiver.next() => {
                match incoming {
                    Some(Ok(Message::Close(_))) | None => break,
                    Some(Ok(Message::Ping(data))) => {
                        last_client_seen = Instant::now();
                        if sender.send(Message::Pong(data)).await.is_err() {
                            break;
                        }
                    }
                    // Pong automático de tungstenite: es la única señal de vida real del cliente.
                    Some(Ok(Message::Pong(_))) => {
                        last_client_seen = Instant::now();
                        // Si había quedado relegado por falta de respuesta durante
                        // un cambio de escena, recupera su turno al volver.
                        if live {
                            if let Some(kind) = widget.as_deref() {
                                state.clients.write().await.promote(conn_id, kind);
                            }
                        }
                    }
                    Some(Err(_)) => break,
                    _ => {}
                }
            }
        }
    }

    // Al caerse el primario, el siguiente cliente de alertas toma el TTS.
    state.clients.write().await.unregister(conn_id);
}

async fn serve_alerts_html(
    Query(query): Query<TokenQuery>,
    State(state): State<OverlayState>,
) -> Response {
    serve_overlay_page(&state, &query, "alerts.html").await
}

async fn serve_chat_html(
    Query(query): Query<TokenQuery>,
    State(state): State<OverlayState>,
) -> Response {
    serve_overlay_page(&state, &query, "chat.html").await
}

async fn serve_goals_html(
    Query(query): Query<TokenQuery>,
    State(state): State<OverlayState>,
) -> Response {
    serve_overlay_page(&state, &query, "goals.html").await
}

async fn serve_labels_html(
    Query(query): Query<TokenQuery>,
    State(state): State<OverlayState>,
) -> Response {
    serve_overlay_page(&state, &query, "labels.html").await
}

async fn serve_nowplaying_html(
    Query(query): Query<TokenQuery>,
    State(state): State<OverlayState>,
) -> Response {
    serve_overlay_page(&state, &query, "nowplaying.html").await
}

async fn serve_brb_html(
    Query(query): Query<TokenQuery>,
    State(state): State<OverlayState>,
) -> Response {
    serve_overlay_page(&state, &query, "brb.html").await
}

async fn serve_overlay_page(
    state: &OverlayState,
    query: &TokenQuery,
    filename: &str,
) -> Response {
    if let Err(code) = authorize(state, query).await {
        return code.into_response();
    }
    let path = state.overlays_dir.join(filename);
    match tokio::fs::read_to_string(&path).await {
        Ok(html) => Html(html).into_response(),
        Err(_) => (StatusCode::NOT_FOUND, "overlay not found").into_response(),
    }
}

async fn serve_overlay_asset(
    AxumPath(file): AxumPath<String>,
    Query(query): Query<TokenQuery>,
    State(state): State<OverlayState>,
    headers: HeaderMap,
) -> Response {
    if let Err(code) = authorize(&state, &query).await {
        return code.into_response();
    }
    let Some(path) = safe_child(&state.overlays_dir, &file) else {
        return StatusCode::BAD_REQUEST.into_response();
    };
    serve_file_with_range(&path, &headers, "no-store").await
}

async fn serve_sound_file(
    AxumPath(file): AxumPath<String>,
    Query(query): Query<TokenQuery>,
    State(state): State<OverlayState>,
    headers: HeaderMap,
) -> Response {
    if let Err(code) = authorize(&state, &query).await {
        return code.into_response();
    }
    let Some(path) = safe_child(&state.sounds_dir, &file) else {
        return StatusCode::BAD_REQUEST.into_response();
    };
    serve_file_with_range(&path, &headers, "public, max-age=86400").await
}

async fn serve_media_file(
    AxumPath(file): AxumPath<String>,
    Query(query): Query<TokenQuery>,
    State(state): State<OverlayState>,
    headers: HeaderMap,
) -> Response {
    if let Err(code) = authorize(&state, &query).await {
        return code.into_response();
    }
    let Some(path) = safe_child(&state.media_dir, &file) else {
        return StatusCode::BAD_REQUEST.into_response();
    };
    serve_file_with_range(&path, &headers, "public, max-age=86400").await
}

async fn serve_tts_audio(
    AxumPath(id): AxumPath<String>,
    Query(query): Query<TokenQuery>,
    State(state): State<OverlayState>,
) -> Response {
    if let Err(code) = authorize(&state, &query).await {
        return code.into_response();
    }
    let bytes = {
        let guard = state.tts_audio.read().await;
        guard.get(&id).map(|slice| slice.to_vec())
    };
    match bytes {
        Some(data) => (
            StatusCode::OK,
            [
                (header::CONTENT_TYPE, "audio/mpeg"),
                (header::CACHE_CONTROL, "no-store"),
            ],
            data,
        )
            .into_response(),
        None => StatusCode::NOT_FOUND.into_response(),
    }
}

async fn serve_music_cover(
    Query(query): Query<TokenQuery>,
    State(state): State<OverlayState>,
) -> Response {
    if let Err(code) = authorize(&state, &query).await {
        return code.into_response();
    }
    let cover = state.cover_bytes.read().await.clone();
    match cover {
        Some((mime, bytes)) => (
            StatusCode::OK,
            [
                (header::CONTENT_TYPE, mime.as_str()),
                (header::CACHE_CONTROL, "no-store"),
            ],
            bytes,
        )
            .into_response(),
        None => StatusCode::NOT_FOUND.into_response(),
    }
}

fn safe_child(root: &Path, requested: &str) -> Option<PathBuf> {
    let file_name = Path::new(requested).file_name()?;
    let candidate = root.join(file_name);
    if candidate.starts_with(root) {
        Some(candidate)
    } else {
        None
    }
}

fn mime_for_path(path: &Path) -> &'static str {
    match path
        .extension()
        .and_then(|ext| ext.to_str())
        .map(|s| s.to_ascii_lowercase())
        .as_deref()
    {
        Some("html") => "text/html; charset=utf-8",
        Some("js") => "text/javascript; charset=utf-8",
        Some("css") => "text/css; charset=utf-8",
        Some("json") => "application/json; charset=utf-8",
        Some("svg") => "image/svg+xml",
        Some("png") => "image/png",
        Some("jpg" | "jpeg") => "image/jpeg",
        Some("webp") => "image/webp",
        Some("gif") => "image/gif",
        Some("mp3") => "audio/mpeg",
        Some("wav") => "audio/wav",
        Some("ogg") => "audio/ogg",
        Some("m4a") => "audio/mp4",
        Some("webm") => "video/webm",
        Some("mp4") => "video/mp4",
        _ => "application/octet-stream",
    }
}

async fn serve_file_with_range(
    path: &Path,
    headers: &HeaderMap,
    cache_control: &'static str,
) -> Response {
    let Ok(mut file) = tokio::fs::File::open(path).await else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let Ok(meta) = file.metadata().await else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    let total = meta.len();
    let content_type = mime_for_path(path);

    if let Some(range_val) = headers.get(header::RANGE).and_then(|v| v.to_str().ok()) {
        if let Some((start, end)) = parse_byte_range(range_val, total) {
            let len = end - start + 1;
            if file.seek(std::io::SeekFrom::Start(start)).await.is_err() {
                return StatusCode::INTERNAL_SERVER_ERROR.into_response();
            }
            let stream = stream_limited_file(file.take(len));
            return Response::builder()
                .status(StatusCode::PARTIAL_CONTENT)
                .header(header::CONTENT_TYPE, content_type)
                .header(header::ACCEPT_RANGES, "bytes")
                .header(header::CACHE_CONTROL, cache_control)
                .header(header::CONTENT_RANGE, format!("bytes {start}-{end}/{total}"))
                .header(header::CONTENT_LENGTH, len.to_string())
                .body(Body::from_stream(stream))
                .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response());
        }
        return Response::builder()
            .status(StatusCode::RANGE_NOT_SATISFIABLE)
            .header(header::CONTENT_RANGE, format!("bytes */{total}"))
            .body(Body::empty())
            .unwrap_or_else(|_| StatusCode::RANGE_NOT_SATISFIABLE.into_response());
    }

    let stream = stream_limited_file(file.take(total));
    Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, content_type)
        .header(header::ACCEPT_RANGES, "bytes")
        .header(header::CACHE_CONTROL, cache_control)
        .header(header::CONTENT_LENGTH, total.to_string())
        .body(Body::from_stream(stream))
        .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response())
}

fn stream_limited_file(
    reader: tokio::io::Take<tokio::fs::File>,
) -> impl futures_util::Stream<Item = Result<Bytes, std::io::Error>> + Send {
    stream::try_unfold(reader, |mut r| async move {
        let mut buf = vec![0u8; 64 * 1024];
        let n = r.read(&mut buf).await?;
        if n == 0 {
            Ok(None)
        } else {
            buf.truncate(n);
            Ok(Some((Bytes::from(buf), r)))
        }
    })
}

fn parse_byte_range(header_value: &str, total: u64) -> Option<(u64, u64)> {
    let spec = header_value.strip_prefix("bytes=")?.trim();
    let (start_str, end_str) = spec.split_once('-')?;
    if total == 0 {
        return None;
    }
    if start_str.is_empty() {
        let suffix: u64 = end_str.parse().ok()?;
        if suffix == 0 {
            return None;
        }
        let start = total.saturating_sub(suffix);
        return Some((start, total - 1));
    }
    let start: u64 = start_str.parse().ok()?;
    let end = if end_str.is_empty() {
        total - 1
    } else {
        end_str.parse::<u64>().ok()?.min(total - 1)
    };
    (start < total && start <= end).then_some((start, end))
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::http::Request;
    use tower::ServiceExt;

    fn test_state(root: &Path) -> OverlayState {
        let (tx, _) = broadcast::channel(16);
        OverlayState {
            token: Arc::new(RwLock::new(String::from("secret_token_123456"))),
            overlays_dir: root.join("overlays"),
            sounds_dir: root.join("sounds"),
            media_dir: root.join("media"),
            tx,
            overlays_cfg: Arc::new(RwLock::new(OverlaysConfig::default())),
            labels: Arc::new(RwLock::new(LabelSnapshot::default())),
            now_playing: Arc::new(RwLock::new(NowPlayingState::default())),
            cover_bytes: Arc::new(RwLock::new(None)),
            tts_audio: Arc::new(RwLock::new(TtsAudioStore::default())),
            clients: Arc::new(RwLock::new(ClientRegistry::default())),
            pending_tts: Arc::new(RwLock::new(VecDeque::new())),
        }
    }

    #[tokio::test]
    async fn overlay_routes_require_matching_token() {
        let dir = tempfile::tempdir().expect("tempdir");
        std::fs::create_dir_all(dir.path().join("overlays")).expect("dir");
        std::fs::write(dir.path().join("overlays/alerts.html"), "<h1>ok</h1>").expect("write");

        let app = build_router(test_state(dir.path()));

        let denied = app
            .clone()
            .oneshot(Request::get("/alerts").body(Body::empty()).expect("req"))
            .await
            .expect("resp");
        assert_eq!(denied.status(), StatusCode::UNAUTHORIZED);

        let allowed = app
            .oneshot(
                Request::get("/alerts?token=secret_token_123456")
                    .body(Body::empty())
                    .expect("req"),
            )
            .await
            .expect("resp");
        assert_eq!(allowed.status(), StatusCode::OK);
    }

    #[tokio::test]
    async fn brb_route_and_webp_asset_require_token_and_serve_mime() {
        let dir = tempfile::tempdir().expect("tempdir");
        std::fs::create_dir_all(dir.path().join("overlays")).expect("dir");
        std::fs::write(dir.path().join("overlays/brb.html"), "<main>brb</main>").expect("write");
        std::fs::write(dir.path().join("overlays/loop-brb.webp"), b"RIFF0000WEBP").expect("webp");

        let app = build_router(test_state(dir.path()));

        let denied = app
            .clone()
            .oneshot(Request::get("/brb").body(Body::empty()).expect("req"))
            .await
            .expect("resp");
        assert_eq!(denied.status(), StatusCode::UNAUTHORIZED);

        let page_ok = app
            .clone()
            .oneshot(
                Request::get("/brb?token=secret_token_123456")
                    .body(Body::empty())
                    .expect("req"),
            )
            .await
            .expect("resp");
        assert_eq!(page_ok.status(), StatusCode::OK);

        let webp_ok = app
            .oneshot(
                Request::get("/assets/loop-brb.webp?token=secret_token_123456")
                    .body(Body::empty())
                    .expect("req"),
            )
            .await
            .expect("resp");
        assert_eq!(webp_ok.status(), StatusCode::OK);
        assert_eq!(
            webp_ok.headers().get(header::CONTENT_TYPE).and_then(|v| v.to_str().ok()),
            Some("image/webp")
        );
    }

    #[test]
    fn tts_audio_store_outlives_the_largest_configurable_queue() {
        // maxQueueSize se puede configurar hasta 50 en la UI; el store no debe desalojar antes.
        let mut store = TtsAudioStore::default();
        for i in 0..50 {
            store.insert(format!("id{i}"), vec![i as u8]);
        }
        assert!(store.get("id0").is_some());
        assert!(store.get("id49").is_some());
    }

    #[test]
    fn parse_byte_range_handles_open_and_bounded_ranges() {
        assert_eq!(parse_byte_range("bytes=0-3", 10), Some((0, 3)));
        assert_eq!(parse_byte_range("bytes=5-", 10), Some((5, 9)));
        assert_eq!(parse_byte_range("bytes=-2", 10), Some((8, 9)));
        assert_eq!(parse_byte_range("bytes=12-15", 10), None);
    }

    #[test]
    fn tts_primary_prefers_chat_and_promotes_on_disconnect() {
        let mut reg = ClientRegistry::default();
        reg.register(1, "alerts");
        assert!(reg.is_primary_tts(1));

        // El chat manda sobre alertas.
        reg.register(2, "chat");
        assert!(reg.is_primary_tts(2));
        assert!(!reg.is_primary_tts(1));

        // Un segundo chat no le saca el turno al primero.
        reg.register(3, "chat");
        assert!(reg.is_primary_tts(2));

        // Si se cae el primario, pasa al otro chat; después vuelve a alertas.
        reg.unregister(2);
        assert!(reg.is_primary_tts(3));
        reg.unregister(3);
        assert!(reg.is_primary_tts(1));
        reg.unregister(1);
        assert!(!reg.has_primary());
    }
}
