pub mod activity;
pub mod alerts;
pub mod automod;
pub mod chatbot;
pub mod config;
pub mod error;
pub mod events;
pub mod kick;
pub mod music;
pub mod overlay_server;
pub mod tts;

use activity::{ActivityEntry, ActivityLog};
use alerts::{synthetic_test_event, AlertMatcher, TriggeredAlert};
use automod::{AutoMod, ModLogEntry};
use chatbot::{Chatbot, ChatbotContext, CommandAction};
use config::{sanitize_asset_filename, write_bytes_atomic, AppConfig, AppPaths, ConfigStore};
use error::{AppError, AppResult};
use events::{
    ChatRole, ChatUser, EventKind, KickEvent, KickStatusSnapshot, LabelSnapshot, SessionStatus,
};
use kick::{KickClient, SessionKind};
use music::smtc::read_current_smtc;
use music::{MusicPlayer, MusicSnapshot};
use overlay_server::OverlayServer;
use serde::Serialize;
use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;
use std::sync::{Arc, OnceLock};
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
    pub music: MusicSnapshot,
    pub mod_logs: Vec<ModLogEntry>,
    pub labels: LabelSnapshot,
}

pub struct AppRuntime {
    pub config_store: Arc<ConfigStore>,
    pub kick: Arc<KickClient>,
    pub overlay: Arc<Mutex<OverlayServer>>,
    pub alerts: Arc<Mutex<AlertMatcher>>,
    pub tts: Arc<TtsQueue>,
    pub chatbot: Arc<Mutex<Chatbot>>,
    pub automod: Arc<Mutex<AutoMod>>,
    pub music: Arc<Mutex<MusicPlayer>>,
    pub yt_resolver: music::youtube::YoutubeResolver,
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
                        rt.kick.close_session_windows(&app).await;
                        rt.overlay.lock().await.shutdown();
                    });
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            get_boot_state,
            save_config,
            connect_kick,
            disconnect_kick,
            open_kick_login,
            refresh_kick_session,
            logout_kick_session,
            start_kick_oauth,
            kick_oauth_status,
            disconnect_kick_oauth,
            send_kick_chat,
            delete_kick_message,
            timeout_kick_user,
            test_alert_rule,
            trigger_quick_test_event,
            upload_local_asset,
            overlay_clients,
            list_activity,
            list_tts_voices,
            validate_fish_key,
            test_tts_voice,
            set_tts_muted,
            clear_tts_queue,
            skip_tts_current,
            clear_tts_cache,
            test_chatbot_command,
            add_music_request,
            set_music_playing,
            skip_music_track,
            remove_music_track,
            clear_music_queue,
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
        automod: Arc::new(Mutex::new(AutoMod::new())),
        music: Arc::new(Mutex::new(MusicPlayer::new())),
        yt_resolver: music::youtube::YoutubeResolver::new(),
        labels: Arc::new(Mutex::new(LabelSnapshot::default())),
        activity: Arc::new(Mutex::new(ActivityLog::default())),
        recent_events: Arc::new(Mutex::new(VecDeque::new())),
        event_tx,
    };

    spawn_event_pipeline(app.clone(), &runtime, event_rx);
    spawn_tts_worker(app.clone(), &runtime);
    spawn_timer_and_smtc_loops(app.clone(), &runtime);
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
    let automod = Arc::clone(&rt.automod);
    let music = Arc::clone(&rt.music);
    let yt_resolver = rt.yt_resolver.clone();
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
                &automod,
                &music,
                &yt_resolver,
                &labels,
                &recent,
                event,
            )
            .await;
        }
    });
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
    automod: &Arc<Mutex<AutoMod>>,
    music: &Arc<Mutex<MusicPlayer>>,
    yt_resolver: &music::youtube::YoutubeResolver,
    labels: &Arc<Mutex<LabelSnapshot>>,
    recent: &Arc<Mutex<VecDeque<KickEvent>>>,
    mut event: KickEvent,
) {
    let cfg = config_store.snapshot_arc().await;
    let needs_roles = event.kind == EventKind::Chat
        && !event.test
        && (event.message.trim_start().starts_with('!')
            || (cfg.tts.enabled
                && cfg.tts.trigger_mode == config::TtsTriggerMode::AllChat
                && cfg.tts.min_role == crate::events::ChatRole::Follower));
    if needs_roles {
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
        if !is_own {
            let mod_decision = {
                let mut am = automod.lock().await;
                am.evaluate(&cfg.automod, &event)
            };
            if let Some(decision) = mod_decision {
                let logs = automod.lock().await.logs();
                let _ = app.emit("kickflip:automod", &logs);
                let kick_clone = Arc::clone(kick);
                let app_clone = app.clone();
                let msg_id = event.id.clone();
                let username = event.user.username.clone();
                tokio::spawn(async move {
                    match decision.action {
                        config::ModActionKind::Delete => {
                            let _ = kick_clone.delete_message(&app_clone, &msg_id).await;
                        }
                        config::ModActionKind::Timeout => {
                            let mins = (decision.timeout_seconds / 60).max(1);
                            let _ = kick_clone.ban_or_timeout(&app_clone, &username, Some(mins), false).await;
                        }
                        config::ModActionKind::Ban => {
                            let _ = kick_clone.ban_or_timeout(&app_clone, &username, None, true).await;
                        }
                    }
                });
                return;
            }
        }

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

    // Update labels & goals on stream events
    update_labels_and_goals(config_store, overlay, labels, &event).await;

    // Alert rules
    let mut alert_spoke_tts = false;
    let alertable = !matches!(
        event.kind,
        EventKind::Chat
            | EventKind::MessageDeleted
            | EventKind::ModAction
            | EventKind::StreamStatus
            | EventKind::Poll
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

    // Music song requests (!sr / !skip / reward)
    if let Some(query) = {
        let m = music.lock().await;
        m.extract_song_request_query(&event, &cfg.music).map(str::to_string)
    } {
        let app_c = app.clone();
        let kick_c = Arc::clone(kick);
        let overlay_c = Arc::clone(overlay);
        let music_c = Arc::clone(music);
        let labels_c = Arc::clone(labels);
        let cfg_store_c = Arc::clone(config_store);
        let yt_c = yt_resolver.clone();
        let cfg_c = Arc::clone(&cfg);
        let requester = event.user.display_name.clone();
        tokio::spawn(async move {
            handle_song_request(
                &app_c,
                &kick_c,
                &overlay_c,
                &music_c,
                &yt_c,
                &labels_c,
                &cfg_store_c,
                &cfg_c,
                &requester,
                &query,
            )
            .await;
        });
    } else if cfg.music.requests_enabled
        && event.kind == EventKind::Chat
        && event.message.trim().eq_ignore_ascii_case("!skip")
        && event.user.has_at_least(cfg.music.min_role)
    {
        let msg = {
            let mut m = music.lock().await;
            m.vote_skip(
                &event.user.username,
                event.user.has_at_least(ChatRole::Moderator),
                &cfg.music,
            )
        };
        if let Some(reply) = msg {
            sync_music_state(app, overlay, music, labels, config_store, &cfg).await;
            let kick_c = Arc::clone(kick);
            let app_c = app.clone();
            tokio::spawn(async move {
                let _ = kick_c.send_chat_message(&app_c, &reply).await;
            });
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
        let (now_playing, queue_summary) = {
            let m = music.lock().await;
            (m.now_playing_text(&cfg.music), m.queue_summary())
        };
        let ctx = ChatbotContext::from_status(&status, &now_playing, &queue_summary);

        let mut cb_cfg = cfg.chatbot.clone();
        let action = chatbot.lock().await.handle_message(&mut cb_cfg, &event, &ctx);

        if let Some(act) = action {
            match act {
                CommandAction::Reply(text) => {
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
                        let kick_c = Arc::clone(kick);
                        let app_c = app.clone();
                        tokio::spawn(async move {
                            if let Err(err) = kick_c.send_chat_message(&app_c, &text).await {
                                tracing::warn!(error = %err, "bot reply failed");
                                let _ = app_c.emit(
                                    "kickflip:chatbot-error",
                                    serde_json::json!({ "message": err.to_string() }),
                                );
                            }
                        });
                    }
                }
                CommandAction::PermitUser { username, seconds } => {
                    automod.lock().await.permit_user(&username, seconds);
                    let kick_c = Arc::clone(kick);
                    let app_c = app.clone();
                    tokio::spawn(async move {
                        let text =
                            format!("@{username} tiene permiso para enlaces por {seconds}s.");
                        if let Err(err) = kick_c.send_chat_message(&app_c, &text).await {
                            tracing::warn!(error = %err, "bot reply failed");
                            let _ = app_c.emit(
                                "kickflip:chatbot-error",
                                serde_json::json!({ "message": err.to_string() }),
                            );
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
        EventKind::Poll => "encuesta",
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
            tts_planned = !tts.is_muted().await;
            if tts_planned {
                tts_planned = tts
                    .enqueue_raw(&alert.username, tts_text, &cfg.tts)
                    .await
                    .is_some();
            }
            if !tts_planned {
                let reason = if tts.is_muted().await {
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
    let _ = app.emit("kickflip:alert", &alert);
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

async fn update_labels_and_goals(
    config_store: &Arc<ConfigStore>,
    overlay: &Arc<Mutex<OverlayServer>>,
    labels: &Arc<Mutex<LabelSnapshot>>,
    event: &KickEvent,
) {
    if event.test {
        return;
    }
    let mut changed = false;
    let snap = {
        let mut guard = labels.lock().await;
        match event.kind {
            EventKind::Follow => {
                guard.latest_follower = event.user.display_name.clone();
                if event.amount > 0 {
                    guard.followers = event.amount;
                } else {
                    guard.followers += 1;
                }
                changed = true;
            }
            EventKind::Sub => {
                guard.latest_sub = event.user.display_name.clone();
                guard.subs_session += 1;
                changed = true;
            }
            EventKind::GiftSub => {
                guard.latest_sub = format!("{} (x{})", event.user.display_name, event.amount);
                guard.subs_session += event.amount.max(1);
                changed = true;
            }
            EventKind::Kicks => {
                guard.latest_kicks = format!("{} ({})", event.user.display_name, event.amount);
                guard.kicks_session += event.amount;
                if event.amount >= guard.top_kicks_amount {
                    guard.top_kicks_amount = event.amount;
                    guard.top_kicks_user = event.user.display_name.clone();
                }
                changed = true;
            }
            _ => {}
        }
        guard.clone()
    };

    if !changed {
        return;
    }

    let delta_subs = match event.kind {
        EventKind::Sub => 1,
        EventKind::GiftSub => event.amount.max(1),
        _ => 0,
    };
    let delta_kicks = if event.kind == EventKind::Kicks {
        event.amount
    } else {
        0
    };

    let updated = config_store
        .update_in_memory(|cfg| {
            if event.kind == EventKind::Follow {
                if let Some(goal) = cfg.overlays.goals.get_mut("followers") {
                    goal.current = if event.amount > 0 { event.amount } else { goal.current + 1 };
                }
            }
            if delta_subs > 0 {
                if let Some(goal) = cfg.overlays.goals.get_mut("subs") {
                    goal.current += delta_subs;
                }
            }
            if delta_kicks > 0 {
                if let Some(goal) = cfg.overlays.goals.get_mut("kicks") {
                    goal.current += delta_kicks;
                }
            }
        })
        .await;
    overlay.lock().await.sync_config(updated.overlays.clone()).await;

    overlay.lock().await.sync_labels(snap.clone()).await;
    if updated.write_label_files {
        write_label_txt_files(config_store.paths(), &snap).await;
    }
}

async fn write_label_txt_files(paths: &AppPaths, snap: &LabelSnapshot) {
    static LAST_WRITTEN: OnceLock<std::sync::Mutex<HashMap<&'static str, String>>> = OnceLock::new();
    let dir = paths.labels_dir.clone();
    let entries = [
        ("latest_follower.txt", snap.latest_follower.clone()),
        ("latest_sub.txt", snap.latest_sub.clone()),
        ("latest_kicks.txt", snap.latest_kicks.clone()),
        (
            "top_kicks.txt",
            if snap.top_kicks_user.is_empty() {
                String::new()
            } else {
                format!("{} ({})", snap.top_kicks_user, snap.top_kicks_amount)
            },
        ),
        ("viewers.txt", snap.viewers.to_string()),
        ("followers.txt", snap.followers.to_string()),
        ("now_playing.txt", snap.now_playing.clone()),
    ];
    let _ = tokio::task::spawn_blocking(move || {
        let cache = LAST_WRITTEN.get_or_init(|| std::sync::Mutex::new(HashMap::new()));
        let mut guard = cache.lock().unwrap_or_else(|e| e.into_inner());
        for (name, content) in entries {
            if guard.get(name).is_some_and(|prev| prev == &content) {
                continue;
            }
            if write_bytes_atomic(&dir.join(name), content.as_bytes()).is_ok() {
                guard.insert(name, content);
            }
        }
    })
    .await;
}

fn spawn_tts_worker(app: AppHandle, rt: &AppRuntime) {
    let config_store = Arc::clone(&rt.config_store);
    let tts = Arc::clone(&rt.tts);
    let overlay = Arc::clone(&rt.overlay);

    tokio::spawn(async move {
        loop {
            tts.wait_for_item().await;
            loop {
                if tts.is_muted().await {
                    break;
                }
                let Some(item) = tts.pop_next_fresh().await else {
                    break;
                };
                let cfg = config_store.snapshot_arc().await.tts.clone();
                if !cfg.enabled || tts.is_muted().await {
                    break;
                }
                let overlay_ready = {
                    let ov = overlay.lock().await;
                    ov.has_tts_client().await
                };
                // Automático = una sola copia: suena en el overlay si hay uno
                // conectado, y si no en la app. Nunca en los dos.
                let (play_app, mut send_overlay) = match cfg.output_target {
                    config::TtsAudioOutput::AppOnly => (true, false),
                    config::TtsAudioOutput::OverlayOnly => (false, true),
                    config::TtsAudioOutput::OverlayAndApp => (true, true),
                    config::TtsAudioOutput::Auto => (!overlay_ready, overlay_ready),
                };
                let synth = tts.synthesize_item(&item, &cfg).await;
                let payload = match synth {
                    Ok(bytes) => {
                        let audio_url = overlay.lock().await.store_tts_audio(item.id.clone(), bytes).await;
                        TtsPlayPayload {
                            id: item.id.clone(),
                            text: item.text.clone(),
                            username: item.username.clone(),
                            audio_url,
                            use_web_speech: false,
                            volume: cfg.volume,
                            speed: cfg.speed,
                            target: cfg.output_target,
                        }
                    }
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
                        // Si la única salida posible es el overlay, se descarta:
                        // CEF no trae voces y el overlay se traba ~15s por ítem.
                        if !play_app {
                            let _ = app.emit("kickflip:tts-status", &tts.status().await);
                            continue;
                        }
                        TtsPlayPayload {
                            id: item.id.clone(),
                            text: item.text.clone(),
                            username: item.username.clone(),
                            audio_url: String::new(),
                            use_web_speech: true,
                            volume: cfg.volume,
                            speed: cfg.speed,
                            target: cfg.output_target,
                        }
                    }
                };
                // Web Speech solo existe en la app, nunca en el browser source de OBS.
                if payload.use_web_speech {
                    send_overlay = false;
                }
                if play_app {
                    let _ = app.emit("kickflip:tts-play", &payload);
                }
                let _ = app.emit("kickflip:tts-status", &tts.status().await);
                if send_overlay {
                    overlay
                        .lock()
                        .await
                        .broadcast_tts(&serde_json::json!({
                            "type": "tts",
                            "tts": &payload,
                        }))
                        .await;
                }
            }
        }
    });
}

fn spawn_timer_and_smtc_loops(app: AppHandle, rt: &AppRuntime) {
    let config_store = Arc::clone(&rt.config_store);
    let kick = Arc::clone(&rt.kick);
    let chatbot = Arc::clone(&rt.chatbot);
    let music = Arc::clone(&rt.music);
    let overlay = Arc::clone(&rt.overlay);
    let labels = Arc::clone(&rt.labels);

    tokio::spawn(async move {
        let mut smtc_tick = tokio::time::interval(std::time::Duration::from_secs(3));
        let mut timer_tick = tokio::time::interval(std::time::Duration::from_secs(15));
        let mut flush_tick = tokio::time::interval(std::time::Duration::from_secs(20));
        loop {
            tokio::select! {
                _ = smtc_tick.tick() => {
                    let cfg = config_store.snapshot_arc().await;
                    if !cfg.music.smtc_enabled {
                        continue;
                    }
                    let filter = cfg.music.smtc_source_filter.clone();
                    let last_key = music.lock().await.smtc_track_key();
                    if let Ok(track) = tokio::task::spawn_blocking(move || read_current_smtc(&filter, last_key.as_deref())).await {
                        let changed = music.lock().await.update_smtc(track);
                        if changed {
                            sync_music_state(&app, &overlay, &music, &labels, &config_store, &cfg).await;
                        }
                    }
                }
                _ = timer_tick.tick() => {
                    let cfg = config_store.snapshot_arc().await;
                    if !cfg.chatbot.enabled || !cfg.chatbot.timers.iter().any(|t| t.enabled) {
                        continue;
                    }
                    let status = kick.status().await;
                    if !matches!(status.state, events::ConnectionState::Connected) {
                        continue;
                    }
                    let (np, q_sum) = {
                        let m = music.lock().await;
                        (m.now_playing_text(&cfg.music), m.queue_summary())
                    };
                    let ctx = ChatbotContext::from_status(&status, &np, &q_sum);
                    let due = chatbot.lock().await.poll_due_timers(&cfg.chatbot, &ctx);
                    for msg in due {
                        let kick_c = Arc::clone(&kick);
                        let app_c = app.clone();
                        tokio::spawn(async move {
                            let _ = kick_c.send_chat_message(&app_c, &msg).await;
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

#[allow(clippy::too_many_arguments)]
async fn handle_song_request(
    app: &AppHandle,
    kick: &Arc<KickClient>,
    overlay: &Arc<Mutex<OverlayServer>>,
    music: &Arc<Mutex<MusicPlayer>>,
    yt_resolver: &music::youtube::YoutubeResolver,
    labels: &Arc<Mutex<LabelSnapshot>>,
    config_store: &Arc<ConfigStore>,
    cfg: &AppConfig,
    requester: &str,
    query: &str,
) {
    let resolved = yt_resolver.resolve(query).await.map_err(|e| e.to_string());
    let result = match resolved {
        Ok(info) => {
            let mut m = music.lock().await;
            m.enqueue_resolved(info, requester, &cfg.music, false)
        }
        Err(err) => Err(err),
    };
    match result {
        Ok(track) => {
            sync_music_state(app, overlay, music, labels, config_store, cfg).await;
            let _ = kick
                .send_chat_message(app, &format!("Agregada a la cola: {} (por @{requester})", track.title))
                .await;
        }
        Err(err) => {
            let _ = kick.send_chat_message(app, &err).await;
        }
    }
}

async fn sync_music_state(
    app: &AppHandle,
    overlay: &Arc<Mutex<OverlayServer>>,
    music: &Arc<Mutex<MusicPlayer>>,
    labels: &Arc<Mutex<LabelSnapshot>>,
    config_store: &Arc<ConfigStore>,
    cfg: &AppConfig,
) {
    let (port, token) = {
        let ov = overlay.lock().await;
        (ov.port(), ov.token().await)
    };
    let (snap, cover, np_text) = {
        let m = music.lock().await;
        (
            m.snapshot(&cfg.music, port, &token),
            m.current_cover(),
            m.now_playing_text(&cfg.music),
        )
    };
    overlay
        .lock()
        .await
        .sync_now_playing(snap.active_overlay.clone(), cover)
        .await;
    let label_snap = {
        let mut l = labels.lock().await;
        l.now_playing = np_text;
        l.clone()
    };
    overlay.lock().await.sync_labels(label_snap.clone()).await;
    if cfg.write_label_files {
        write_label_txt_files(config_store.paths(), &label_snap).await;
    }
    let _ = app.emit("kickflip:music", &snap);
}

// --- Tauri IPC Commands ---

#[tauri::command]
async fn get_boot_state(state: State<'_, Arc<AppRuntime>>) -> Result<AppBootPayload, String> {
    let cfg = state.config_store.snapshot().await;
    let status = state.kick.status().await;
    let (port, token) = {
        let ov = state.overlay.lock().await;
        (ov.port(), ov.token().await)
    };
    let recent_events = state.recent_events.lock().await.iter().cloned().collect();
    let tts_status = state.tts.status().await;
    let music = state.music.lock().await.snapshot(&cfg.music, port, &token);
    let mod_logs = state.automod.lock().await.logs();
    let labels = state.labels.lock().await.clone();

    Ok(AppBootPayload {
        config: cfg,
        status,
        overlay_base_url: format!("http://127.0.0.1:{port}"),
        recent_events,
        tts_status,
        music,
        mod_logs,
        labels,
    })
}

#[tauri::command]
async fn save_config(
    app: AppHandle,
    next: AppConfig,
    state: State<'_, Arc<AppRuntime>>,
) -> Result<AppConfig, String> {
    let saved = state.config_store.replace(next).await.map_err(String::from)?;
    {
        let ov = state.overlay.lock().await;
        ov.sync_token(saved.overlay_token.clone()).await;
        ov.sync_config(saved.overlays.clone()).await;
    }
    let _ = app.emit("kickflip:config", &saved);
    Ok(saved)
}

#[tauri::command]
async fn connect_kick(
    app: AppHandle,
    channel_slug: String,
    state: State<'_, Arc<AppRuntime>>,
) -> Result<KickStatusSnapshot, String> {
    let cfg = state
        .config_store
        .update(|draft| draft.channel_slug = channel_slug.clone())
        .await
        .map_err(String::from)?;

    let app_for_cb = app.clone();
    let labels_for_cb = Arc::clone(&state.labels);
    let overlay_for_cb = Arc::clone(&state.overlay);
    let cfg_store_for_cb = Arc::clone(&state.config_store);
    let on_status = Arc::new(move |snap: KickStatusSnapshot| {
        let _ = app_for_cb.emit("kickflip:status", &snap);
        let labels_c = Arc::clone(&labels_for_cb);
        let overlay_c = Arc::clone(&overlay_for_cb);
        let cfg_store_c = Arc::clone(&cfg_store_for_cb);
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
            let label_snap = {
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
                l.clone()
            };
            overlay_c.lock().await.sync_labels(label_snap.clone()).await;
            if cfg_store_c.snapshot_arc().await.write_label_files {
                write_label_txt_files(cfg_store_c.paths(), &label_snap).await;
            }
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

#[tauri::command]
async fn open_kick_login(
    app: AppHandle,
    kind: SessionKind,
    state: State<'_, Arc<AppRuntime>>,
) -> Result<(), String> {
    state.kick.open_login_window(&app, kind).map_err(String::from)
}

#[tauri::command]
async fn refresh_kick_session(
    app: AppHandle,
    kind: SessionKind,
    state: State<'_, Arc<AppRuntime>>,
) -> Result<SessionStatus, String> {
    let session = state
        .kick
        .refresh_session_status(&app, kind)
        .await
        .map_err(String::from)?;
    let _ = app.emit("kickflip:status", &state.kick.status().await);
    Ok(session)
}

#[tauri::command]
async fn logout_kick_session(
    app: AppHandle,
    kind: SessionKind,
    state: State<'_, Arc<AppRuntime>>,
) -> Result<(), String> {
    state
        .kick
        .logout_session(&app, kind)
        .await
        .map_err(String::from)?;
    let _ = app.emit("kickflip:status", &state.kick.status().await);
    Ok(())
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct KickOAuthStatus {
    pub connected: bool,
    pub expired: bool,
    pub expires_at: u64,
    pub user_name: String,
}

impl KickOAuthStatus {
    fn from_tokens(tokens: Option<kick::oauth::KickTokens>) -> Self {
        match tokens {
            Some(t) if !t.access_token.is_empty() => Self {
                connected: true,
                expired: t.is_expired(),
                expires_at: t.expires_at,
                user_name: t.user_name,
            },
            _ => Self {
                connected: false,
                expired: false,
                expires_at: 0,
                user_name: String::new(),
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
    Ok(KickOAuthStatus::from_tokens(Some(tokens)))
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
async fn timeout_kick_user(
    app: AppHandle,
    username: String,
    minutes: u64,
    state: State<'_, Arc<AppRuntime>>,
) -> Result<(), String> {
    state
        .kick
        .ban_or_timeout(&app, &username, Some(minutes), false)
        .await
        .map_err(String::from)
}

#[tauri::command]
async fn test_alert_rule(
    app: AppHandle,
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
    let _ = app.emit("kickflip:test-triggered", &rule_id);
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

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct OverlayClients {
    counts: HashMap<String, usize>,
    alerts_duplicates: bool,
}

/// Cuántos overlays hay conectados por widget. `alertsDuplicates` en true
/// significa que el mismo overlay está abierto dos veces (audio duplicado).
#[tauri::command]
async fn overlay_clients(state: State<'_, Arc<AppRuntime>>) -> Result<OverlayClients, String> {
    let overlay = state.overlay.lock().await;
    Ok(OverlayClients {
        counts: overlay.client_counts().await,
        alerts_duplicates: overlay.alerts_duplicate().await,
    })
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
        state
            .overlay
            .lock()
            .await
            .broadcast_tts_control(&serde_json::json!({ "type": "ttsSkip" }));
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
    state.overlay.lock().await.broadcast_tts_control(
        &serde_json::json!({
            "type": "ttsClear"
        }),
    );
    Ok(st)
}

#[tauri::command]
async fn skip_tts_current(
    app: AppHandle,
    state: State<'_, Arc<AppRuntime>>,
) -> Result<(), String> {
    let _ = app.emit("kickflip:tts-skip", true);
    state.overlay.lock().await.broadcast_tts_control(
        &serde_json::json!({
            "type": "ttsSkip"
        }),
    );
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
    let (np, q_sum) = {
        let m = state.music.lock().await;
        (m.now_playing_text(&cfg.music), m.queue_summary())
    };
    let ctx = ChatbotContext::from_status(&status, &np, &q_sum);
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
        Some(CommandAction::Reply(msg)) => Ok(msg),
        Some(CommandAction::PermitUser { username, seconds }) => {
            Ok(format!("Permitido @{username} por {seconds}s"))
        }
        None => Err(String::from("No coincidió ningún comando activo.")),
    }
}

#[tauri::command]
async fn add_music_request(
    app: AppHandle,
    query: String,
    state: State<'_, Arc<AppRuntime>>,
) -> Result<MusicSnapshot, String> {
    let cfg = state.config_store.snapshot_arc().await;
    let info = state
        .yt_resolver
        .resolve(&query)
        .await
        .map_err(|e| e.to_string())?;
    {
        let mut m = state.music.lock().await;
        m.enqueue_resolved(info, "Streamer", &cfg.music, true)?;
    }
    sync_music_state(
        &app,
        &state.overlay,
        &state.music,
        &state.labels,
        &state.config_store,
        &cfg,
    )
    .await;
    let (port, token) = {
        let ov = state.overlay.lock().await;
        (ov.port(), ov.token().await)
    };
    Ok(state.music.lock().await.snapshot(&cfg.music, port, &token))
}

#[tauri::command]
async fn set_music_playing(
    app: AppHandle,
    playing: bool,
    state: State<'_, Arc<AppRuntime>>,
) -> Result<MusicSnapshot, String> {
    let cfg = state.config_store.snapshot_arc().await;
    state.music.lock().await.set_request_playing(playing);
    sync_music_state(
        &app,
        &state.overlay,
        &state.music,
        &state.labels,
        &state.config_store,
        &cfg,
    )
    .await;
    let (port, token) = {
        let ov = state.overlay.lock().await;
        (ov.port(), ov.token().await)
    };
    Ok(state.music.lock().await.snapshot(&cfg.music, port, &token))
}

#[tauri::command]
async fn skip_music_track(
    app: AppHandle,
    state: State<'_, Arc<AppRuntime>>,
) -> Result<MusicSnapshot, String> {
    let cfg = state.config_store.snapshot_arc().await;
    state.music.lock().await.advance();
    sync_music_state(
        &app,
        &state.overlay,
        &state.music,
        &state.labels,
        &state.config_store,
        &cfg,
    )
    .await;
    let (port, token) = {
        let ov = state.overlay.lock().await;
        (ov.port(), ov.token().await)
    };
    Ok(state.music.lock().await.snapshot(&cfg.music, port, &token))
}

#[tauri::command]
async fn remove_music_track(
    app: AppHandle,
    track_id: String,
    state: State<'_, Arc<AppRuntime>>,
) -> Result<MusicSnapshot, String> {
    let cfg = state.config_store.snapshot_arc().await;
    state.music.lock().await.remove_from_queue(&track_id);
    sync_music_state(
        &app,
        &state.overlay,
        &state.music,
        &state.labels,
        &state.config_store,
        &cfg,
    )
    .await;
    let (port, token) = {
        let ov = state.overlay.lock().await;
        (ov.port(), ov.token().await)
    };
    Ok(state.music.lock().await.snapshot(&cfg.music, port, &token))
}

#[tauri::command]
async fn clear_music_queue(
    app: AppHandle,
    state: State<'_, Arc<AppRuntime>>,
) -> Result<MusicSnapshot, String> {
    let cfg = state.config_store.snapshot_arc().await;
    state.music.lock().await.clear_queue();
    sync_music_state(
        &app,
        &state.overlay,
        &state.music,
        &state.labels,
        &state.config_store,
        &cfg,
    )
    .await;
    let (port, token) = {
        let ov = state.overlay.lock().await;
        (ov.port(), ov.token().await)
    };
    Ok(state.music.lock().await.snapshot(&cfg.music, port, &token))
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
