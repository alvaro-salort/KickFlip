pub mod activity;
pub mod alerts;
pub mod chatbot;
pub mod config;
pub mod error;
pub mod events;
pub mod kick;
pub mod overlay_server;
pub mod tts;

use activity::{ActivityEntry, ActivityLog};
use alerts::{synthetic_test_event, AlertMatcher, TriggeredAlert};
use chatbot::{Chatbot, ChatbotContext, CommandResult};
use config::{sanitize_asset_filename, write_bytes_atomic, AppConfig, AppPaths, ConfigStore};
use error::{AppError, AppResult};
use events::{ChatRole, ChatUser, EventKind, KickEvent, KickStatusSnapshot, LabelSnapshot};
use kick::KickClient;
use overlay_server::OverlayServer;
use serde::Serialize;
use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;
use std::sync::Arc;
use tauri::{AppHandle, Emitter, Manager, State};
use tokio::sync::{mpsc, Mutex};
use tts::fish_audio::{KeyValidationResult, VoiceInfo};
use tts::{TtsPlayPayload, TtsQueue, TtsStatus};

const MAX_EVENT_FEED: usize = 200;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppBootPayload {
    pub config: AppConfig,
    pub status: KickStatusSnapshot,
    pub overlay_base_url: String,
    pub recent_events: Vec<KickEvent>,
    pub tts_status: TtsStatus,
    pub labels: LabelSnapshot,
}

pub struct AppRuntime {
    pub config_store: Arc<ConfigStore>,
    pub kick: Arc<KickClient>,
    pub overlay: Arc<Mutex<OverlayServer>>,
    pub alerts: Arc<Mutex<AlertMatcher>>,
    pub tts: Arc<TtsQueue>,
    pub chatbot: Arc<Mutex<Chatbot>>,
    pub labels: Arc<Mutex<LabelSnapshot>>,
    pub activity: Arc<Mutex<ActivityLog>>,
    pub recent_events: Arc<Mutex<VecDeque<KickEvent>>>,
    pub event_tx: mpsc::Sender<KickEvent>,
}

pub fn run() {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .init();

    tauri::Builder::default()
        // Una sola instancia: dos KickFlip abiertos = dos conexiones a Kick,
        // dos servidores de overlay y eventos/TTS duplicados.
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.unminimize();
                let _ = window.show();
                let _ = window.set_focus();
            }
        }))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .setup(|app| {
            let handle = app.handle().clone();
            let runtime = tauri::async_runtime::block_on(init_runtime(&handle))
                .map_err(|err| Box::new(err) as Box<dyn std::error::Error>)?;
            app.manage(Arc::new(runtime));
            Ok(())
        })
        .on_window_event(|window, event| {
            if window.label() == "main" {
                if let tauri::WindowEvent::CloseRequested { .. } = event {
                    let app = window.app_handle().clone();
                    tauri::async_runtime::block_on(async move {
                        let rt = app.state::<Arc<AppRuntime>>();
                        let _ = rt.config_store.flush_if_dirty().await;
                        rt.kick.disconnect().await;
                        rt.overlay.lock().await.shutdown();
                    });
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            get_boot_state,
            save_alerts,
            save_tts,
            save_chatbot,
            save_overlays,
            save_network,
            connect_kick,
            disconnect_kick,
            start_kick_oauth,
            kick_oauth_status,
            disconnect_kick_oauth,
            send_kick_chat,
            delete_kick_message,
            test_alert_rule,
            trigger_quick_test_event,
            upload_local_asset,
            list_activity,
            list_tts_voices,
            validate_fish_key,
            test_tts_voice,
            set_tts_muted,
            clear_tts_queue,
            skip_tts_current,
            clear_tts_cache,
            test_chatbot_command,
            export_config_json,
            write_backup_file,
            import_config_json,
            kick_bridge_callback,
            check_for_update,
            install_update,
        ])
        .run(tauri::generate_context!())
        .expect("error running KickFlip");
}

fn is_portable_mode() -> bool {
    std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(|dir| dir.join("portable.flag").exists() || dir.join("kickflip-data").exists()))
        .unwrap_or(false)
}

async fn init_runtime(app: &AppHandle) -> AppResult<AppRuntime> {
    let data_dir = if is_portable_mode() {
        std::env::current_exe()
            .ok()
            .and_then(|exe| exe.parent().map(|dir| dir.join("kickflip-data")))
            .ok_or_else(|| AppError::Config(String::from("no se pudo resolver carpeta portable")))?
    } else {
        app.path()
            .app_data_dir()
            .map_err(|err| AppError::Config(err.to_string()))?
    };
    let paths = AppPaths::from_root(data_dir)?;
    let config_store = Arc::new(ConfigStore::load(paths.clone())?);
    let cfg = config_store.snapshot().await;

    let overlays_dir = resolve_overlays_dir(app);
    let overlay = OverlayServer::start(
        &cfg,
        overlays_dir,
        paths.sounds_dir.clone(),
        paths.media_dir.clone(),
    )
    .await?;

    let (event_tx, event_rx) = mpsc::channel::<KickEvent>(256);

    let runtime = AppRuntime {
        config_store,
        kick: Arc::new(KickClient::new(paths.clone())),
        overlay: Arc::new(Mutex::new(overlay)),
        alerts: Arc::new(Mutex::new(AlertMatcher::new())),
        tts: Arc::new(TtsQueue::new(paths.tts_cache_dir.clone())),
        chatbot: Arc::new(Mutex::new(Chatbot::new())),
        labels: Arc::new(Mutex::new(LabelSnapshot::default())),
        activity: Arc::new(Mutex::new(ActivityLog::default())),
        recent_events: Arc::new(Mutex::new(VecDeque::new())),
        event_tx,
    };

    spawn_event_pipeline(app.clone(), &runtime, event_rx);
    spawn_tts_worker(app.clone(), &runtime);
    spawn_timer_loop(app.clone(), &runtime);
    spawn_startup_update_check(app.clone());

    Ok(runtime)
}

fn spawn_startup_update_check(app: AppHandle) {
    if cfg!(debug_assertions) || is_portable_mode() {
        return;
    }
    tokio::spawn(async move {
        tokio::time::sleep(std::time::Duration::from_secs(4)).await;
        use tauri_plugin_updater::UpdaterExt;
        let Ok(updater) = app.updater() else {
            return;
        };
        if let Ok(Some(update)) = updater.check().await {
            let _ = app.emit(
                "kickflip:update-available",
                serde_json::json!({
                    "version": update.version,
                    "notes": update.body.unwrap_or_default(),
                }),
            );
        }
    });
}

fn resolve_overlays_dir(app: &AppHandle) -> PathBuf {
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            let portable_overlays = dir.join("overlays");
            if portable_overlays.exists() {
                return portable_overlays;
            }
        }
    }
    if let Ok(res_dir) = app.path().resource_dir() {
        let direct = res_dir.join("overlays");
        if direct.exists() {
            return direct;
        }
        let up = res_dir.join("_up_").join("overlays");
        if up.exists() {
            return up;
        }
    }
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .map(|p| p.join("overlays"))
        .unwrap_or_else(|| PathBuf::from("overlays"))
}

fn spawn_event_pipeline(
    app: AppHandle,
    rt: &AppRuntime,
    mut event_rx: mpsc::Receiver<KickEvent>,
) {
    let config_store = Arc::clone(&rt.config_store);
    let kick = Arc::clone(&rt.kick);
    let overlay = Arc::clone(&rt.overlay);
    let alerts = Arc::clone(&rt.alerts);
    let tts = Arc::clone(&rt.tts);
    let chatbot = Arc::clone(&rt.chatbot);
    let labels = Arc::clone(&rt.labels);
    let recent = Arc::clone(&rt.recent_events);

    tokio::spawn(async move {
        while let Some(event) = event_rx.recv().await {
            process_single_event(
                &app,
                &config_store,
                &kick,
                &overlay,
                &alerts,
                &tts,
                &chatbot,
                &labels,
                &recent,
                event,
            )
            .await;
        }
    });
}

/// Los roles solo se consultan cuando algo realmente los exige. Antes se
/// consultaba en cada `!mensaje`, y un fallo de Cloudflare podía frenar el
/// pipeline varios segundos.
fn event_needs_roles(cfg: &AppConfig, event: &KickEvent) -> bool {
    if event.kind != EventKind::Chat || event.test {
        return false;
    }
    let trimmed = event.message.trim();
    let tts_needs_roles = cfg.tts.enabled
        && cfg.tts.min_role > ChatRole::Everyone
        && (cfg.tts.trigger_mode == config::TtsTriggerMode::AllChat
            || (cfg.tts.trigger_mode == config::TtsTriggerMode::CommandOnly
                && trimmed.starts_with('!')));
    if tts_needs_roles {
        return true;
    }
    if !trimmed.starts_with('!') || !cfg.chatbot.enabled {
        return false;
    }
    let trigger = trimmed
        .split_whitespace()
        .next()
        .unwrap_or("")
        .to_lowercase();
    cfg.chatbot
        .commands
        .iter()
        .any(|cmd| cmd.enabled && cmd.min_role > ChatRole::Everyone && chatbot::matches_command(cmd, &trigger))
}

#[allow(clippy::too_many_arguments)]
async fn process_single_event(
    app: &AppHandle,
    config_store: &Arc<ConfigStore>,
    kick: &Arc<KickClient>,
    overlay: &Arc<Mutex<OverlayServer>>,
    alerts: &Arc<Mutex<AlertMatcher>>,
    tts: &Arc<TtsQueue>,
    chatbot: &Arc<Mutex<Chatbot>>,
    labels: &Arc<Mutex<LabelSnapshot>>,
    recent: &Arc<Mutex<VecDeque<KickEvent>>>,
    mut event: KickEvent,
) {
    let cfg = config_store.snapshot_arc().await;
    if event_needs_roles(&cfg, &event) {
        kick.enrich_chat_roles(&mut event).await;
    }
    if event.kind == EventKind::Follow && !event.test {
        // Los eventos sin nombre pueden ser follows o unfollows. Solo dejamos
        // pasar los que suben el contador; los del sondeo ya están confirmados.
        let current = kick.status().await.followers;
        if kick::follow_event_is_stale(&event, current) {
            return;
        }
    }
    // Store recent events (unless it's a deletion tombstone) and emit to frontend UI
    if event.kind != EventKind::MessageDeleted {
        let mut guard = recent.lock().await;
        if guard.iter().any(|existing| existing.id == event.id) {
            return;
        }
        while guard.len() >= MAX_EVENT_FEED {
            guard.pop_back();
        }
        guard.push_front(event.clone());
    } else if !event.target_id.is_empty() {
        recent.lock().await.retain(|e| e.id != event.target_id);
    }
    let _ = app.emit("kickflip:event", &event);

    if event.kind == EventKind::Follow && !event.test {
        // Evita que el sondeo del contador dispare la misma alerta otra vez.
        kick.note_follow(event.amount).await;
    }

    let (overlay_port, overlay_token) = {
        let ov = overlay.lock().await;
        (ov.port(), ov.token().await)
    };

    // Broadcast chat messages to /chat overlay unless blocked by automod
    if event.kind == EventKind::Chat {
        let is_own = !event.test && kick.is_own_recent_message(&event.user.username, &event.message).await;

        overlay.lock().await.broadcast_to(
            "chat",
            &serde_json::json!({
                "type": "chat",
                "event": &event,
            }),
        );

        if is_own {
            return;
        }
    } else if event.kind == EventKind::MessageDeleted {
        overlay.lock().await.broadcast_to(
            "chat",
            &serde_json::json!({
                "type": "deleteMessage",
                "id": &event.target_id,
            }),
        );
    }

    // Contadores de la sesión para En vivo / Inicio (solo en memoria).
    update_session_counters(labels, &event).await;

    // Alert rules
    let mut alert_spoke_tts = false;
    let alertable = !matches!(
        event.kind,
        EventKind::Chat
            | EventKind::MessageDeleted
            | EventKind::ModAction
            | EventKind::StreamStatus
    );
    if alertable {
        if cfg.overlays.alerts_paused {
            record_activity(
                app,
                "alerts",
                format!("Alerta de {} omitida", event_kind_label(event.kind)),
                String::from("Las alertas están pausadas en Widgets."),
                "skipped",
            )
            .await;
        } else {
            let matched = {
                let mut matcher = alerts.lock().await;
                matcher.match_with_reason(&cfg.alerts, &event, overlay_port, &overlay_token)
            };
            if let Some(alert) = matched.alert {
                alert_spoke_tts = alert.tts_text.is_some();
                record_activity(
                    app,
                    "alerts",
                    format!("Alerta de {}", event_kind_label(event.kind)),
                    format!("{} · {}", alert.title, alert.subtitle),
                    "shown",
                )
                .await;
                emit_alert(app, overlay, tts, &cfg, alert).await;
            } else if let Some(reason) = matched.skip_reason {
                record_activity(
                    app,
                    "alerts",
                    format!("Alerta de {} omitida", event_kind_label(event.kind)),
                    reason,
                    "skipped",
                )
                .await;
            }
        }
    }

    // TTS queue (skip if alert already spoke TTS for this event)
    if !alert_spoke_tts {
        if let Some(_queued) = tts.enqueue_from_event(&event, &cfg.tts).await {
            let st = tts.status().await;
            let _ = app.emit("kickflip:tts-status", &st);
        }
    }

    // Chatbot commands & line tracking
    if event.kind == EventKind::Chat {
        let mut bot = chatbot.lock().await;
        bot.record_chat_line(&cfg.chatbot);
        let trimmed = event.message.trim();
        if !cfg.chatbot.enabled || !trimmed.starts_with('!') {
            return;
        }
        drop(bot);

        let status = kick.status().await;
        let ctx = ChatbotContext::from_status(&status, "", "");

        let mut cb_cfg = cfg.chatbot.clone();
        let result = chatbot.lock().await.handle_message(&mut cb_cfg, &event, &ctx);

        match result {
            CommandResult::NotACommand => {}
            CommandResult::Skipped { trigger, reason } => {
                if !event.test {
                    record_activity(
                        app,
                        "commands",
                        format!("Comando {trigger} omitido"),
                        reason.to_string(),
                        "skipped",
                    )
                    .await;
                }
            }
            CommandResult::Reply { trigger, text } => {
                let counts: HashMap<String, u64> =
                    cb_cfg.commands.iter().map(|c| (c.id.clone(), c.counter)).collect();
                config_store
                    .update_in_memory(|draft| {
                        for cmd in &mut draft.chatbot.commands {
                            if let Some(val) = counts.get(&cmd.id) {
                                cmd.counter = cmd.counter.max(*val);
                            }
                        }
                    })
                    .await;
                if !event.test {
                    record_activity(
                        app,
                        "commands",
                        format!("Comando {trigger} respondió"),
                        text.clone(),
                        "shown",
                    )
                    .await;
                    let kick_c = Arc::clone(kick);
                    let app_c = app.clone();
                    tokio::spawn(async move {
                        if let Err(err) = kick_c.send_chat_message(&app_c, &text).await {
                            tracing::warn!(error = %err, "bot reply failed");
                            let _ = app_c.emit(
                                "kickflip:chatbot-error",
                                serde_json::json!({ "message": err.user_message() }),
                            );
                            record_activity(
                                &app_c,
                                "commands",
                                format!("No se pudo responder {trigger}"),
                                err.user_message(),
                                "error",
                            )
                            .await;
                        }
                    });
                }
            }
        }
    }
}

fn event_kind_label(kind: EventKind) -> &'static str {
    match kind {
        EventKind::Chat => "chat",
        EventKind::Follow => "follow",
        EventKind::Sub => "suscripción",
        EventKind::GiftSub => "subs regaladas",
        EventKind::Kicks => "Kicks",
        EventKind::Raid => "raid",
        EventKind::Reward => "canje",
        EventKind::MessageDeleted => "mensaje borrado",
        EventKind::ModAction => "moderación",
        EventKind::StreamStatus => "estado del stream",
    }
}

async fn record_activity(
    app: &AppHandle,
    category: &str,
    title: String,
    detail: String,
    outcome: &str,
) {
    let rt = app.state::<Arc<AppRuntime>>();
    let entry = rt.activity.lock().await.push(category, title, detail, outcome);
    let _ = app.emit("kickflip:activity", &entry);
}

async fn emit_alert(
    app: &AppHandle,
    overlay: &Arc<Mutex<OverlayServer>>,
    tts: &Arc<TtsQueue>,
    cfg: &AppConfig,
    alert: TriggeredAlert,
) {
    let mut tts_planned = false;
    if cfg.tts.enabled {
        if let Some(tts_text) = &alert.tts_text {
            // Si el TTS está muteado no va a hablar: la alerta debe sonar igual.
            tts_planned = !tts.is_muted();
            if tts_planned {
                tts_planned = tts
                    .enqueue_raw(&alert.username, tts_text, &cfg.tts)
                    .await
                    .is_some();
            }
            if !tts_planned {
                let reason = if tts.is_muted() {
                    "El TTS está muteado."
                } else {
                    "El texto quedó vacío después del filtro."
                };
                record_activity(
                    app,
                    "tts",
                    String::from("Alerta sin voz"),
                    reason.to_string(),
                    "skipped",
                )
                .await;
            }
        }
    } else if alert.tts_text.is_some() {
        record_activity(
            app,
            "tts",
            String::from("Alerta sin voz"),
            String::from("El TTS está apagado."),
            "skipped",
        )
        .await;
    }
    let _ = app.emit("kickflip:tts-status", &tts.status().await);
    overlay.lock().await.broadcast_to(
        "alerts",
        &serde_json::json!({
            "type": "alert",
            "alert": &alert,
            // La alerta va a hablar: el overlay no debe sumar además su sonido.
            "ttsPlanned": tts_planned,
        }),
    );
}

async fn update_session_counters(labels: &Arc<Mutex<LabelSnapshot>>, event: &KickEvent) {
    if event.test {
        return;
    }
    let mut guard = labels.lock().await;
    match event.kind {
        EventKind::Follow => {
            guard.latest_follower = event.user.display_name.clone();
            if event.amount > 0 {
                guard.followers = event.amount;
            } else {
                guard.followers += 1;
            }
        }
        EventKind::Sub => {
            guard.latest_sub = event.user.display_name.clone();
            guard.subs_session += 1;
        }
        EventKind::GiftSub => {
            guard.latest_sub = format!("{} (x{})", event.user.display_name, event.amount);
            guard.subs_session += event.amount.max(1);
        }
        EventKind::Kicks => {
            guard.latest_kicks = format!("{} ({})", event.user.display_name, event.amount);
            guard.kicks_session += event.amount;
            if event.amount >= guard.top_kicks_amount {
                guard.top_kicks_amount = event.amount;
                guard.top_kicks_user = event.user.display_name.clone();
            }
        }
        _ => {}
    }
}

fn spawn_tts_worker(app: AppHandle, rt: &AppRuntime) {
    let config_store = Arc::clone(&rt.config_store);
    let tts = Arc::clone(&rt.tts);
    let overlay = Arc::clone(&rt.overlay);

    tokio::spawn(async move {
        loop {
            tts.wait_for_item().await;
            loop {
                if tts.is_muted() {
                    break;
                }
                let Some(item) = tts.pop_next_fresh().await else {
                    break;
                };
                let cfg = config_store.snapshot_arc().await.tts.clone();
                if !cfg.enabled || tts.is_muted() {
                    break;
                }
                // La voz se sintetiza siempre a MP3 y la reproduce la app de
                // escritorio: un único reproductor, sin depender de OBS.
                let bytes = match tts.synthesize_item(&item, &cfg).await {
                    Ok(bytes) => bytes,
                    Err(err) => {
                        tracing::warn!(error = %err, "tts synthesis failed");
                        let _ = app.emit("kickflip:tts-error", serde_json::json!({ "message": &err }));
                        record_activity(
                            &app,
                            "tts",
                            format!("No se pudo generar la voz de @{}", item.username),
                            err.clone(),
                            "error",
                        )
                        .await;
                        let _ = app.emit("kickflip:tts-status", &tts.status().await);
                        continue;
                    }
                };
                let audio_url = overlay
                    .lock()
                    .await
                    .store_tts_audio(item.id.clone(), bytes)
                    .await;
                let payload = TtsPlayPayload {
                    id: item.id.clone(),
                    text: item.text.clone(),
                    username: item.username.clone(),
                    audio_url,
                    volume: cfg.volume,
                    speed: cfg.speed,
                };
                let _ = app.emit("kickflip:tts-play", &payload);
                let _ = app.emit("kickflip:tts-status", &tts.status().await);
            }
        }
    });
}

fn spawn_timer_loop(app: AppHandle, rt: &AppRuntime) {
    let config_store = Arc::clone(&rt.config_store);
    let kick = Arc::clone(&rt.kick);
    let chatbot = Arc::clone(&rt.chatbot);

    tokio::spawn(async move {
        let mut timer_tick = tokio::time::interval(std::time::Duration::from_secs(15));
        let mut flush_tick = tokio::time::interval(std::time::Duration::from_secs(20));
        loop {
            tokio::select! {
                _ = timer_tick.tick() => {
                    let cfg = config_store.snapshot_arc().await;
                    if !cfg.chatbot.enabled || !cfg.chatbot.timers.iter().any(|t| t.enabled) {
                        continue;
                    }
                    let status = kick.status().await;
                    if !matches!(status.state, events::ConnectionState::Connected) {
                        continue;
                    }
                    let ctx = ChatbotContext::from_status(&status, "", "");
                    let due = chatbot.lock().await.poll_due_timers(&cfg.chatbot, &ctx);
                    for msg in due {
                        let kick_c = Arc::clone(&kick);
                        let app_c = app.clone();
                        tokio::spawn(async move {
                            if let Err(err) = kick_c.send_chat_message(&app_c, &msg).await {
                                tracing::warn!(error = %err, "timer message failed");
                                record_activity(
                                    &app_c,
                                    "commands",
                                    String::from("No se pudo enviar un timer"),
                                    err.user_message(),
                                    "error",
                                )
                                .await;
                            }
                        });
                    }
                }
                _ = flush_tick.tick() => {
                    if let Err(err) = config_store.flush_if_dirty().await {
                        tracing::warn!(error = %err, "failed to flush config");
                    }
                }
            }
        }
    });
}

// --- Tauri IPC Commands ---

#[tauri::command]
async fn get_boot_state(state: State<'_, Arc<AppRuntime>>) -> Result<AppBootPayload, String> {
    let cfg = state.config_store.snapshot().await;
    let status = state.kick.status().await;
    let port = state.overlay.lock().await.port();
    let recent_events = state.recent_events.lock().await.iter().cloned().collect();
    let tts_status = state.tts.status().await;
    let labels = state.labels.lock().await.clone();

    Ok(AppBootPayload {
        config: cfg,
        status,
        overlay_base_url: format!("http://127.0.0.1:{port}"),
        recent_events,
        tts_status,
        labels,
    })
}

async fn persist_section<F>(
    app: &AppHandle,
    state: &Arc<AppRuntime>,
    mutate: F,
) -> Result<AppConfig, String>
where
    F: FnOnce(&mut AppConfig),
{
    let saved = state
        .config_store
        .update(mutate)
        .await
        .map_err(String::from)?;
    {
        let ov = state.overlay.lock().await;
        ov.sync_token(saved.overlay_token.clone()).await;
        ov.sync_config(saved.overlays.clone()).await;
    }
    let _ = app.emit("kickflip:config", &saved);
    Ok(saved)
}

#[tauri::command]
async fn save_alerts(
    app: AppHandle,
    alerts: Vec<config::AlertRule>,
    state: State<'_, Arc<AppRuntime>>,
) -> Result<AppConfig, String> {
    let rt = Arc::clone(state.inner());
    persist_section(&app, &rt, |draft| draft.alerts = alerts).await
}

#[tauri::command]
async fn save_tts(
    app: AppHandle,
    tts: config::TtsConfig,
    state: State<'_, Arc<AppRuntime>>,
) -> Result<AppConfig, String> {
    let rt = Arc::clone(state.inner());
    persist_section(&app, &rt, |draft| draft.tts = tts).await
}

#[tauri::command]
async fn save_chatbot(
    app: AppHandle,
    chatbot: config::ChatbotConfig,
    state: State<'_, Arc<AppRuntime>>,
) -> Result<AppConfig, String> {
    let rt = Arc::clone(state.inner());
    let saved = persist_section(&app, &rt, move |draft| {
        // Nunca bajar el contador: el backend incrementó mientras la vista
        // tenía una copia vieja.
        let previous: HashMap<String, u64> = draft
            .chatbot
            .commands
            .iter()
            .map(|cmd| (cmd.id.clone(), cmd.counter))
            .collect();
        draft.chatbot = chatbot;
        for cmd in &mut draft.chatbot.commands {
            if let Some(prev) = previous.get(&cmd.id) {
                cmd.counter = cmd.counter.max(*prev);
            }
        }
    })
    .await?;
    Ok(saved)
}

#[tauri::command]
async fn save_overlays(
    app: AppHandle,
    overlays: config::OverlaysConfig,
    state: State<'_, Arc<AppRuntime>>,
) -> Result<AppConfig, String> {
    let rt = Arc::clone(state.inner());
    persist_section(&app, &rt, |draft| draft.overlays = overlays).await
}

#[tauri::command]
async fn save_network(
    app: AppHandle,
    overlay_port: u16,
    overlay_token: String,
    state: State<'_, Arc<AppRuntime>>,
) -> Result<AppConfig, String> {
    let rt = Arc::clone(state.inner());
    let port = overlay_port.clamp(1024, 65530);
    persist_section(&app, &rt, move |draft| {
        draft.overlay_port = port;
        let token = overlay_token.trim();
        if token.len() >= 16 {
            draft.overlay_token = token.to_string();
        }
    })
    .await
}

#[tauri::command]
async fn connect_kick(
    app: AppHandle,
    channel_slug: String,
    state: State<'_, Arc<AppRuntime>>,
) -> Result<KickStatusSnapshot, String> {
    let previous_slug = state.kick.status().await.channel_slug;
    let cfg = state
        .config_store
        .update(|draft| draft.channel_slug = channel_slug.clone())
        .await
        .map_err(String::from)?;

    let app_for_cb = app.clone();
    let labels_for_cb = Arc::clone(&state.labels);
    let on_status = Arc::new(move |snap: KickStatusSnapshot| {
        let _ = app_for_cb.emit("kickflip:status", &snap);
        let labels_c = Arc::clone(&labels_for_cb);
        tokio::spawn(async move {
            let uptime_text = if snap.is_live {
                snap.started_at
                    .map(|st| {
                        let secs = (chrono::Utc::now() - st).num_seconds().max(0);
                        let h = secs / 3600;
                        let m = (secs % 3600) / 60;
                        format!("{h}h {m:02}m")
                    })
                    .unwrap_or_default()
            } else {
                String::new()
            };
            let mut l = labels_c.lock().await;
            if l.viewers == snap.viewers
                && l.followers == snap.followers
                && l.uptime_text == uptime_text
            {
                return;
            }
            l.viewers = snap.viewers;
            if snap.followers > 0 {
                l.followers = snap.followers;
            }
            l.uptime_text = uptime_text;
        });
    });

    let snap = state
        .kick
        .connect(
            &app,
            &cfg.channel_slug,
            state.event_tx.clone(),
            on_status,
        )
        .await
        .map_err(String::from)?;

    if previous_slug != cfg.channel_slug {
        // Cambió el canal: ni los eventos ni los roles cacheados del anterior sirven.
        state.recent_events.lock().await.clear();
        state.kick.clear_role_cache().await;
    }

    if !snap.channel_slug.is_empty() && snap.channel_slug != cfg.channel_slug {
        let canonical = snap.channel_slug.clone();
        let updated_cfg = state
            .config_store
            .update_in_memory(|draft| draft.channel_slug = canonical)
            .await;
        let _ = app.emit("kickflip:config", updated_cfg.as_ref());
    }

    Ok(snap)
}

#[tauri::command]
async fn disconnect_kick(
    app: AppHandle,
    state: State<'_, Arc<AppRuntime>>,
) -> Result<KickStatusSnapshot, String> {
    let snap = state.kick.disconnect().await;
    let _ = app.emit("kickflip:status", &snap);
    Ok(snap)
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct KickOAuthStatus {
    pub connected: bool,
    pub expired: bool,
    pub expires_at: u64,
    pub user_name: String,
    /// Canal de la cuenta autorizada (solo lo completa el login).
    pub channel_slug: String,
}

impl KickOAuthStatus {
    fn from_tokens(tokens: Option<kick::oauth::KickTokens>) -> Self {
        match tokens {
            Some(t) if !t.access_token.is_empty() => Self {
                connected: true,
                // El access token vence cada pocas horas y se renueva solo; solo
                // está "vencida" si ya no hay con qué renovarla.
                expired: t.is_expired() && t.refresh_token.is_empty(),
                expires_at: t.expires_at,
                user_name: t.user_name,
                channel_slug: String::new(),
            },
            _ => Self {
                connected: false,
                expired: false,
                expires_at: 0,
                user_name: String::new(),
                channel_slug: String::new(),
            },
        }
    }
}

#[tauri::command]
async fn start_kick_oauth(
    app: AppHandle,
    state: State<'_, Arc<AppRuntime>>,
) -> Result<KickOAuthStatus, String> {
    let tokens = kick::oauth::login(&app, state.config_store.paths())
        .await
        .map_err(String::from)?;
    state.kick.set_oauth_status(true, &tokens.user_name).await;
    let _ = app.emit("kickflip:status", &state.kick.status().await);

    // Con la cuenta autorizada ya sabemos cuál es el canal: si todavía no hay
    // uno configurado, se completa solo y la interfaz puede conectar directo.
    let mut result = KickOAuthStatus::from_tokens(Some(tokens.clone()));
    match kick::official::channel_slug_for(&tokens.access_token, tokens.user_id).await {
        Ok(slug) => {
            let has_channel = !state.config_store.snapshot().await.channel_slug.trim().is_empty();
            if !has_channel {
                let saved = state
                    .config_store
                    .update(|draft| draft.channel_slug = slug.clone())
                    .await
                    .map_err(String::from)?;
                let _ = app.emit("kickflip:config", &saved);
            }
            result.channel_slug = slug;
        }
        Err(err) => tracing::warn!(error = %err, "no se pudo leer el canal de la cuenta autorizada"),
    }
    Ok(result)
}

#[tauri::command]
async fn kick_oauth_status(state: State<'_, Arc<AppRuntime>>) -> Result<KickOAuthStatus, String> {
    Ok(KickOAuthStatus::from_tokens(kick::oauth::load_tokens(
        state.config_store.paths(),
    )))
}

#[tauri::command]
async fn disconnect_kick_oauth(
    app: AppHandle,
    state: State<'_, Arc<AppRuntime>>,
) -> Result<KickOAuthStatus, String> {
    kick::oauth::clear_tokens(state.config_store.paths());
    state.kick.set_oauth_status(false, "").await;
    let _ = app.emit("kickflip:status", &state.kick.status().await);
    Ok(KickOAuthStatus::from_tokens(None))
}

#[tauri::command]
async fn send_kick_chat(
    app: AppHandle,
    message: String,
    state: State<'_, Arc<AppRuntime>>,
) -> Result<(), String> {
    state
        .kick
        .send_chat_message(&app, &message)
        .await
        .map_err(String::from)
}

#[tauri::command]
async fn delete_kick_message(
    app: AppHandle,
    message_id: String,
    state: State<'_, Arc<AppRuntime>>,
) -> Result<(), String> {
    state
        .kick
        .delete_message(&app, &message_id)
        .await
        .map_err(String::from)?;

    // Sacarlo del feed y del overlay apenas Kick confirma, sin esperar el eco de
    // Pusher. Cuando ese eco llegue repite la operación y no pasa nada.
    state.recent_events.lock().await.retain(|e| e.id != message_id);
    state.overlay.lock().await.broadcast_to(
        "chat",
        &serde_json::json!({ "type": "deleteMessage", "id": &message_id }),
    );
    let _ = app.emit(
        "kickflip:event",
        &KickEvent {
            kind: EventKind::MessageDeleted,
            target_id: message_id,
            ..Default::default()
        },
    );
    Ok(())
}

#[tauri::command]
async fn test_alert_rule(
    rule_id: String,
    state: State<'_, Arc<AppRuntime>>,
) -> Result<(), String> {
    let cfg = state.config_store.snapshot().await;
    let rule = cfg
        .alerts
        .iter()
        .find(|r| r.id == rule_id)
        .ok_or_else(|| String::from("regla no encontrada"))?;
    let event = synthetic_test_event(rule);
    state
        .event_tx
        .send(event)
        .await
        .map_err(|err| err.to_string())?;
    Ok(())
}

#[tauri::command]
async fn trigger_quick_test_event(
    kind: EventKind,
    state: State<'_, Arc<AppRuntime>>,
) -> Result<(), String> {
    let event = KickEvent {
        kind,
        user: ChatUser {
            username: String::from("SkaterDemo"),
            display_name: String::from("SkaterDemo"),
            roles: vec![ChatRole::Subscriber],
            ..Default::default()
        },
        amount: match kind {
            EventKind::Kicks => 250,
            EventKind::GiftSub => 5,
            EventKind::Raid => 30,
            _ => 1,
        },
        months: 2,
        reward_title: String::from("Leer TTS"),
        message: String::from("¡Aguante KickFlip en vivo!"),
        test: true,
        ..Default::default()
    };
    state
        .event_tx
        .send(event)
        .await
        .map_err(|err| err.to_string())
}

#[tauri::command]
async fn upload_local_asset(
    kind: String,
    source_path: String,
    state: State<'_, Arc<AppRuntime>>,
) -> Result<String, String> {
    const MAX_UPLOAD_BYTES: u64 = 100 * 1024 * 1024;
    let src = PathBuf::from(&source_path);
    let meta = tokio::fs::metadata(&src)
        .await
        .map_err(|err| format!("no se pudo leer el archivo: {err}"))?;
    if meta.len() > MAX_UPLOAD_BYTES {
        return Err(String::from("el archivo supera el límite de 100 MB"));
    }
    let clean_name = sanitize_asset_filename(&source_path);
    let unique_name = format!("{}_{}", &uuid::Uuid::new_v4().simple().to_string()[..6], clean_name);
    let dest_dir = if kind == "sound" {
        &state.config_store.paths().sounds_dir
    } else {
        &state.config_store.paths().media_dir
    };
    tokio::fs::create_dir_all(dest_dir)
        .await
        .map_err(|err| format!("no se pudo preparar carpeta destino: {err}"))?;
    let dest = dest_dir.join(&unique_name);
    tokio::fs::copy(&src, &dest)
        .await
        .map_err(|err| format!("no se pudo copiar el archivo: {err}"))?;
    Ok(unique_name)
}

#[tauri::command]
async fn list_activity(
    limit: Option<usize>,
    state: State<'_, Arc<AppRuntime>>,
) -> Result<Vec<ActivityEntry>, String> {
    Ok(state.activity.lock().await.list(limit.unwrap_or(50)))
}

#[tauri::command]
async fn list_tts_voices(
    provider: config::TtsProvider,
    api_key: String,
    query: String,
    language: Option<String>,
    state: State<'_, Arc<AppRuntime>>,
) -> Result<Vec<VoiceInfo>, String> {
    Ok(state
        .tts
        .list_voices(provider, &api_key, &query, language.as_deref().unwrap_or(""))
        .await)
}

#[tauri::command]
async fn validate_fish_key(
    api_key: String,
    state: State<'_, Arc<AppRuntime>>,
) -> Result<KeyValidationResult, String> {
    Ok(state.tts.fish_client().validate_api_key(&api_key).await)
}

#[tauri::command]
async fn test_tts_voice(
    text: String,
    state: State<'_, Arc<AppRuntime>>,
) -> Result<(), String> {
    let cfg = state.config_store.snapshot().await;
    if !cfg.tts.enabled {
        return Err(String::from(
            "La voz TTS está apagada. Activá «Leer en voz alta» para probarla.",
        ));
    }
    if state.tts.is_muted() {
        return Err(String::from(
            "La voz TTS está muteada. Desmuteala desde la barra superior para probarla.",
        ));
    }
    let sample = if text.trim().is_empty() {
        "¡Hola! Así suena esta voz en KickFlip"
    } else {
        text.trim()
    };
    state.tts.enqueue_raw("KickFlip", sample, &cfg.tts).await;
    Ok(())
}

#[tauri::command]
async fn set_tts_muted(
    app: AppHandle,
    muted: bool,
    state: State<'_, Arc<AppRuntime>>,
) -> Result<TtsStatus, String> {
    let st = state.tts.set_muted(muted).await;
    let _ = app.emit("kickflip:tts-status", &st);
    if muted {
        let _ = app.emit("kickflip:tts-skip", true);
    }
    Ok(st)
}

#[tauri::command]
async fn clear_tts_queue(
    app: AppHandle,
    state: State<'_, Arc<AppRuntime>>,
) -> Result<TtsStatus, String> {
    let st = state.tts.clear_queue().await;
    let _ = app.emit("kickflip:tts-status", &st);
    Ok(st)
}

#[tauri::command]
async fn skip_tts_current(app: AppHandle) -> Result<(), String> {
    let _ = app.emit("kickflip:tts-skip", true);
    Ok(())
}

#[tauri::command]
async fn clear_tts_cache(state: State<'_, Arc<AppRuntime>>) -> Result<(), String> {
    state.tts.clear_cache().await;
    Ok(())
}

#[tauri::command]
async fn test_chatbot_command(
    trigger: String,
    state: State<'_, Arc<AppRuntime>>,
) -> Result<String, String> {
    let cfg = state.config_store.snapshot().await;
    let status = state.kick.status().await;
    let ctx = ChatbotContext::from_status(&status, "", "");
    let event = KickEvent {
        kind: EventKind::Chat,
        user: ChatUser {
            username: String::from("skater_test"),
            display_name: String::from("SkaterTest"),
            roles: vec![ChatRole::Broadcaster],
            ..Default::default()
        },
        message: trigger,
        test: true,
        ..Default::default()
    };
    let mut cb_cfg = cfg.chatbot.clone();
    let mut bot = state.chatbot.lock().await;
    match bot.handle_message(&mut cb_cfg, &event, &ctx) {
        CommandResult::Reply { text, .. } => Ok(text),
        CommandResult::Skipped { reason, .. } => Err(String::from(reason)),
        CommandResult::NotACommand => Err(String::from("No coincidió ningún comando activo.")),
    }
}

#[tauri::command]
async fn export_config_json(state: State<'_, Arc<AppRuntime>>) -> Result<String, String> {
    let cfg = state.config_store.snapshot().await;
    serde_json::to_string_pretty(&cfg).map_err(|err| err.to_string())
}

#[tauri::command]
async fn write_backup_file(path: String, state: State<'_, Arc<AppRuntime>>) -> Result<(), String> {
    let cfg = state.config_store.snapshot().await;
    let json = serde_json::to_string_pretty(&cfg).map_err(|err| err.to_string())?;
    let dest = PathBuf::from(path);
    tokio::task::spawn_blocking(move || write_bytes_atomic(&dest, json.as_bytes()))
        .await
        .map_err(|err| format!("no se pudo guardar el respaldo: {err}"))?
        .map_err(String::from)
}

#[tauri::command]
async fn import_config_json(
    app: AppHandle,
    raw_json: String,
    state: State<'_, Arc<AppRuntime>>,
) -> Result<AppConfig, String> {
    let parsed: AppConfig = serde_json::from_str(&raw_json)
        .map_err(|err| format!("JSON inválido: {err}"))?;
    let saved = state.config_store.replace(parsed).await.map_err(String::from)?;
    {
        let ov = state.overlay.lock().await;
        ov.sync_token(saved.overlay_token.clone()).await;
        ov.sync_config(saved.overlays.clone()).await;
    }
    let _ = app.emit("kickflip:config", &saved);
    Ok(saved)
}

#[tauri::command]
async fn kick_bridge_callback(
    call_id: String,
    ok: bool,
    payload: Option<serde_json::Value>,
    error: Option<String>,
    state: State<'_, Arc<AppRuntime>>,
) -> Result<(), String> {
    let result = if ok {
        Ok(payload.unwrap_or(serde_json::Value::Null))
    } else {
        Err(error.unwrap_or_else(|| String::from("bridge eval failed")))
    };
    state.kick.pending_calls.resolve(&call_id, result).await;
    Ok(())
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateCheckResult {
    pub available: bool,
    pub current_version: String,
    pub latest_version: String,
    pub notes: String,
    pub portable: bool,
}

#[tauri::command]
async fn check_for_update(app: AppHandle) -> Result<UpdateCheckResult, String> {
    let current = app.package_info().version.to_string();
    if is_portable_mode() {
        return Ok(UpdateCheckResult {
            available: false,
            current_version: current.clone(),
            latest_version: current,
            notes: String::new(),
            portable: true,
        });
    }
    use tauri_plugin_updater::UpdaterExt;
    let updater = app.updater().map_err(|e| format!("updater error: {e}"))?;
    match updater.check().await {
        Ok(Some(update)) => Ok(UpdateCheckResult {
            available: true,
            current_version: current,
            latest_version: update.version,
            notes: update.body.unwrap_or_default(),
            portable: false,
        }),
        Ok(None) => Ok(UpdateCheckResult {
            available: false,
            current_version: current.clone(),
            latest_version: current,
            notes: String::new(),
            portable: false,
        }),
        Err(err) => Err(format!("no se pudo comprobar actualizaciones: {err}")),
    }
}

#[tauri::command]
async fn install_update(
    app: AppHandle,
    state: State<'_, Arc<AppRuntime>>,
) -> Result<(), String> {
    if is_portable_mode() {
        return Err(String::from(
            "La versión portable no se auto-actualiza; bajá el nuevo zip desde Releases.",
        ));
    }
    if state.kick.status().await.is_live {
        return Err(String::from(
            "Estás en vivo. Actualizá cuando termines el stream para no cortar la transmisión.",
        ));
    }
    use tauri_plugin_updater::UpdaterExt;
    let updater = app.updater().map_err(|e| format!("updater error: {e}"))?;
    let Some(update) = updater
        .check()
        .await
        .map_err(|e| format!("no se pudo buscar actualización: {e}"))?
    else {
        return Err(String::from("Ya tenés la última versión instalada."));
    };
    let _ = state.config_store.flush_if_dirty().await;
    // En Windows el plugin lanza el instalador en modo silencioso y cierra
    // este proceso; el NSIS se encarga de reabrir la app al terminar.
    update
        .download_and_install(|_, _| {}, || {})
        .await
        .map_err(|e| format!("error instalando actualización: {e}"))?;
    Ok(())
}
