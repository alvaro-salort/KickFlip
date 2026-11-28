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
use std::collections::VecDeque;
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
    pub labels: Arc<Mutex<LabelSnapshot>>,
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
        .invoke_handler(tauri::generate_handler![
            get_boot_state,
            save_config,
            connect_kick,
            disconnect_kick,
            open_kick_login,
            refresh_kick_session,
            logout_kick_session,
            send_kick_chat,
            delete_kick_message,
            timeout_kick_user,
            test_alert_rule,
            trigger_quick_test_event,
            upload_local_asset,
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
        labels: Arc::new(Mutex::new(LabelSnapshot::default())),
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
    labels: &Arc<Mutex<LabelSnapshot>>,
    recent: &Arc<Mutex<VecDeque<KickEvent>>>,
    event: KickEvent,
) {
    // Store recent events and emit to frontend UI
    {
        let mut guard = recent.lock().await;
        while guard.len() >= MAX_EVENT_FEED {
            guard.pop_back();
        }
        guard.push_front(event.clone());
    }
    let _ = app.emit("kickflip:event", &event);

    let cfg = config_store.snapshot().await;
    let (overlay_port, overlay_token) = {
        let ov = overlay.lock().await;
        (ov.port(), ov.token().to_string())
    };

    // Broadcast chat messages to /chat overlay unless blocked by automod
    if event.kind == EventKind::Chat {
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

        overlay.lock().await.broadcast_json(&serde_json::json!({
            "type": "chat",
            "event": &event,
        }));
    } else if event.kind == EventKind::MessageDeleted {
        overlay.lock().await.broadcast_json(&serde_json::json!({
            "type": "deleteMessage",
            "id": &event.target_id,
        }));
    }

    // Update labels & goals on stream events
    update_labels_and_goals(config_store, overlay, labels, &event).await;

    // Alert rules
    let mut alert_spoke_tts = false;
    if !cfg.overlays.alerts_paused {
        let triggered = {
            let mut matcher = alerts.lock().await;
            matcher.match_and_build(&cfg.alerts, &event, overlay_port, &overlay_token)
        };
        if let Some(alert) = triggered {
            alert_spoke_tts = alert.tts_text.is_some();
            emit_alert(app, overlay, tts, &cfg, alert).await;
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
        handle_song_request(app, kick, overlay, music, &cfg, &event.user.display_name, &query).await;
    } else if event.kind == EventKind::Chat && event.message.trim().eq_ignore_ascii_case("!skip") {
        let msg = {
            let mut m = music.lock().await;
            m.vote_skip(
                &event.user.username,
                event.user.has_at_least(ChatRole::Moderator),
                &cfg.music,
            )
        };
        if let Some(reply) = msg {
            sync_music_state(app, overlay, music, &cfg).await;
            let _ = kick.send_chat_message(app, &reply).await;
        }
    }

    // Chatbot commands & line tracking
    if event.kind == EventKind::Chat {
        let status = kick.status().await;
        let (now_playing, queue_summary) = {
            let m = music.lock().await;
            (m.now_playing_text(&cfg.music), m.queue_summary())
        };
        let ctx = ChatbotContext::from_status(&status, &now_playing, &queue_summary);

        let mut cb_cfg = cfg.chatbot.clone();
        let action = {
            let mut bot = chatbot.lock().await;
            bot.record_chat_line(&cb_cfg);
            bot.handle_message(&mut cb_cfg, &event, &ctx)
        };

        if let Some(act) = action {
            let _ = config_store
                .update(|draft| {
                    draft.chatbot.commands = cb_cfg.commands;
                })
                .await;
            match act {
                CommandAction::Reply(text) => {
                    if !event.test {
                        let _ = kick.send_chat_message(app, &text).await;
                    }
                }
                CommandAction::PermitUser { username, seconds } => {
                    automod.lock().await.permit_user(&username, seconds);
                    let _ = kick
                        .send_chat_message(app, &format!("@{username} tiene permiso para enlaces por {seconds}s."))
                        .await;
                }
            }
        }
    }
}

async fn emit_alert(
    app: &AppHandle,
    overlay: &Arc<Mutex<OverlayServer>>,
    tts: &Arc<TtsQueue>,
    cfg: &AppConfig,
    alert: TriggeredAlert,
) {
    if let Some(tts_text) = &alert.tts_text {
        let _ = tts.enqueue_raw(&alert.username, tts_text, &cfg.tts).await;
    }
    let _ = app.emit("kickflip:alert", &alert);
    overlay.lock().await.broadcast_json(&serde_json::json!({
        "type": "alert",
        "alert": &alert,
    }));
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

    if let Ok(updated) = config_store
        .update(|cfg| {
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
        .await
    {
        overlay.lock().await.sync_config(updated.overlays).await;
    }

    overlay.lock().await.sync_labels(snap.clone()).await;
    if config_store.snapshot().await.write_label_files {
        write_label_txt_files(config_store.paths(), &snap).await;
    }
}

async fn write_label_txt_files(paths: &AppPaths, snap: &LabelSnapshot) {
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
        for (name, content) in entries {
            let _ = write_bytes_atomic(&dir.join(name), content.as_bytes());
        }
    })
    .await;
}

fn spawn_tts_worker(app: AppHandle, rt: &AppRuntime) {
    let config_store = Arc::clone(&rt.config_store);
    let tts = Arc::clone(&rt.tts);
    let overlay = Arc::clone(&rt.overlay);

    tokio::spawn(async move {
        let mut interval = tokio::time::interval(std::time::Duration::from_millis(350));
        loop {
            interval.tick().await;
            let Some(item) = tts.pop_next_fresh().await else {
                continue;
            };
            let cfg = config_store.snapshot().await.tts;
            if *tts.status().await.muted.then_some(true).as_ref().unwrap_or(&false) {
                continue;
            }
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
                    tracing::warn!(error = %err, "tts falling back to webspeech");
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

            let _ = app.emit("kickflip:tts-play", &payload);
            let _ = app.emit("kickflip:tts-status", &tts.status().await);
            if !matches!(cfg.output_target, config::TtsAudioOutput::AppOnly) {
                overlay.lock().await.broadcast_json(&serde_json::json!({
                    "type": "tts",
                    "tts": &payload,
                }));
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
        let mut smtc_tick = tokio::time::interval(std::time::Duration::from_secs(2));
        let mut timer_tick = tokio::time::interval(std::time::Duration::from_secs(15));
        loop {
            tokio::select! {
                _ = smtc_tick.tick() => {
                    let cfg = config_store.snapshot().await;
                    if !cfg.music.smtc_enabled {
                        continue;
                    }
                    let filter = cfg.music.smtc_source_filter.clone();
                    if let Ok(track) = tokio::task::spawn_blocking(move || read_current_smtc(&filter)).await {
                        let changed = music.lock().await.update_smtc(track);
                        if changed {
                            sync_music_state(&app, &overlay, &music, &cfg).await;
                            let np_text = music.lock().await.now_playing_text(&cfg.music);
                            labels.lock().await.now_playing = np_text;
                        }
                    }
                }
                _ = timer_tick.tick() => {
                    let cfg = config_store.snapshot().await;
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
                        let _ = kick.send_chat_message(&app, &msg).await;
                    }
                }
            }
        }
    });
}

async fn handle_song_request(
    app: &AppHandle,
    kick: &Arc<KickClient>,
    overlay: &Arc<Mutex<OverlayServer>>,
    music: &Arc<Mutex<MusicPlayer>>,
    cfg: &AppConfig,
    requester: &str,
    query: &str,
) {
    let resolved = {
        let m = music.lock().await;
        m.resolve_track(query).await
    };
    let result = match resolved {
        Ok(info) => {
            let mut m = music.lock().await;
            m.enqueue_resolved(info, requester, &cfg.music, false)
        }
        Err(err) => Err(err),
    };
    match result {
        Ok(track) => {
            sync_music_state(app, overlay, music, cfg).await;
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
    cfg: &AppConfig,
) {
    let (snap, cover) = {
        let ov = overlay.lock().await;
        let port = ov.port();
        let token = ov.token().to_string();
        drop(ov);
        let m = music.lock().await;
        (m.snapshot(&cfg.music, port, &token), m.current_cover())
    };
    overlay
        .lock()
        .await
        .sync_now_playing(snap.active_overlay.clone(), cover)
        .await;
    let _ = app.emit("kickflip:music", &snap);
}

// --- Tauri IPC Commands ---

#[tauri::command]
async fn get_boot_state(state: State<'_, Arc<AppRuntime>>) -> Result<AppBootPayload, String> {
    let cfg = state.config_store.snapshot().await;
    let status = state.kick.status().await;
    let (port, token) = {
        let ov = state.overlay.lock().await;
        (ov.port(), ov.token().to_string())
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
    next: AppConfig,
    state: State<'_, Arc<AppRuntime>>,
) -> Result<AppConfig, String> {
    let saved = state.config_store.replace(next).await.map_err(String::from)?;
    state
        .overlay
        .lock()
        .await
        .sync_config(saved.overlays.clone())
        .await;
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
    let on_status = Arc::new(move |snap: KickStatusSnapshot| {
        let _ = app_for_cb.emit("kickflip:status", &snap);
    });

    state
        .kick
        .connect(
            &app,
            &cfg.channel_slug,
            &cfg.pusher_cluster,
            &cfg.pusher_key,
            state.event_tx.clone(),
            on_status,
        )
        .await
        .map_err(String::from)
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
        .map_err(String::from)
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
    let src = PathBuf::from(&source_path);
    let bytes = tokio::fs::read(&src)
        .await
        .map_err(|err| format!("no se pudo leer el archivo: {err}"))?;
    let clean_name = sanitize_asset_filename(&source_path);
    let unique_name = format!("{}_{}", &uuid::Uuid::new_v4().simple().to_string()[..6], clean_name);
    let dest_dir = if kind == "sound" {
        &state.config_store.paths().sounds_dir
    } else {
        &state.config_store.paths().media_dir
    };
    let dest = dest_dir.join(&unique_name);
    tokio::fs::write(&dest, bytes)
        .await
        .map_err(|err| format!("no se pudo copiar el archivo: {err}"))?;
    Ok(unique_name)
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
async fn skip_tts_current(
    app: AppHandle,
    state: State<'_, Arc<AppRuntime>>,
) -> Result<(), String> {
    let _ = app.emit("kickflip:tts-skip", true);
    state.overlay.lock().await.broadcast_json(&serde_json::json!({
        "type": "ttsSkip"
    }));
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
    let cfg = state.config_store.snapshot().await;
    let info = {
        let m = state.music.lock().await;
        m.resolve_track(&query).await?
    };
    {
        let mut m = state.music.lock().await;
        m.enqueue_resolved(info, "Streamer", &cfg.music, true)?;
    }
    sync_music_state(&app, &state.overlay, &state.music, &cfg).await;
    let ov = state.overlay.lock().await;
    Ok(state.music.lock().await.snapshot(&cfg.music, ov.port(), ov.token()))
}

#[tauri::command]
async fn set_music_playing(
    app: AppHandle,
    playing: bool,
    state: State<'_, Arc<AppRuntime>>,
) -> Result<MusicSnapshot, String> {
    let cfg = state.config_store.snapshot().await;
    state.music.lock().await.set_request_playing(playing);
    sync_music_state(&app, &state.overlay, &state.music, &cfg).await;
    let ov = state.overlay.lock().await;
    Ok(state.music.lock().await.snapshot(&cfg.music, ov.port(), ov.token()))
}

#[tauri::command]
async fn skip_music_track(
    app: AppHandle,
    state: State<'_, Arc<AppRuntime>>,
) -> Result<MusicSnapshot, String> {
    let cfg = state.config_store.snapshot().await;
    state.music.lock().await.advance();
    sync_music_state(&app, &state.overlay, &state.music, &cfg).await;
    let ov = state.overlay.lock().await;
    Ok(state.music.lock().await.snapshot(&cfg.music, ov.port(), ov.token()))
}

#[tauri::command]
async fn remove_music_track(
    app: AppHandle,
    track_id: String,
    state: State<'_, Arc<AppRuntime>>,
) -> Result<MusicSnapshot, String> {
    let cfg = state.config_store.snapshot().await;
    state.music.lock().await.remove_from_queue(&track_id);
    sync_music_state(&app, &state.overlay, &state.music, &cfg).await;
    let ov = state.overlay.lock().await;
    Ok(state.music.lock().await.snapshot(&cfg.music, ov.port(), ov.token()))
}

#[tauri::command]
async fn clear_music_queue(
    app: AppHandle,
    state: State<'_, Arc<AppRuntime>>,
) -> Result<MusicSnapshot, String> {
    let cfg = state.config_store.snapshot().await;
    state.music.lock().await.clear_queue();
    sync_music_state(&app, &state.overlay, &state.music, &cfg).await;
    let ov = state.overlay.lock().await;
    Ok(state.music.lock().await.snapshot(&cfg.music, ov.port(), ov.token()))
}

#[tauri::command]
async fn export_config_json(state: State<'_, Arc<AppRuntime>>) -> Result<String, String> {
    let cfg = state.config_store.snapshot().await;
    serde_json::to_string_pretty(&cfg).map_err(|err| err.to_string())
}

#[tauri::command]
async fn import_config_json(
    raw_json: String,
    state: State<'_, Arc<AppRuntime>>,
) -> Result<AppConfig, String> {
    let parsed: AppConfig = serde_json::from_str(&raw_json)
        .map_err(|err| format!("JSON inválido: {err}"))?;
    let saved = state.config_store.replace(parsed).await.map_err(String::from)?;
    state
        .overlay
        .lock()
        .await
        .sync_config(saved.overlays.clone())
        .await;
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
async fn install_update(app: AppHandle) -> Result<(), String> {
    if is_portable_mode() {
        return Err(String::from(
            "La versión portable no se auto-actualiza; bajá el nuevo zip desde Releases.",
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
    update
        .download_and_install(|_, _| {}, || {})
        .await
        .map_err(|e| format!("error instalando actualización: {e}"))?;
    app.restart();
}
