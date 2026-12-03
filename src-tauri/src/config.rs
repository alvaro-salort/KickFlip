use crate::error::{AppError, AppResult};
use crate::events::{ChatRole, EventKind};
use rand::RngCore;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tokio::sync::{Mutex, RwLock};

pub const CONFIG_SCHEMA_VERSION: u32 = 1;
pub const DEFAULT_OVERLAY_PORT: u16 = 3877;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum AlertAnimation {
    #[default]
    SlideKick,
    PopSticker,
    GlitchFlip,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AlertRule {
    pub id: String,
    pub name: String,
    pub enabled: bool,
    pub event_kind: EventKind,
    pub min_amount: u64,
    pub reward_match: String,
    pub title_template: String,
    pub subtitle_template: String,
    pub sound_id: String,
    pub media_file: String,
    pub volume: f32,
    pub duration_ms: u64,
    pub cooldown_seconds: u64,
    pub animation: AlertAnimation,
    pub accent_color: String,
    pub speak_tts: bool,
    pub order: u32,
}

impl Default for AlertRule {
    fn default() -> Self {
        Self {
            id: uuid::Uuid::new_v4().to_string(),
            name: String::from("Nueva alerta"),
            enabled: true,
            event_kind: EventKind::Follow,
            min_amount: 0,
            reward_match: String::new(),
            title_template: String::from("{user}"),
            subtitle_template: String::new(),
            sound_id: String::from("builtin:kick-pop"),
            media_file: String::new(),
            volume: 0.85,
            duration_ms: 4500,
            cooldown_seconds: 2,
            animation: AlertAnimation::SlideKick,
            accent_color: String::from("#53FC18"),
            speak_tts: false,
            order: 0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum TtsProvider {
    // La v1.4.0 guardaba "webSpeech"; ahora cae en Edge Neural sin romper el config.
    #[default]
    #[serde(alias = "webSpeech")]
    EdgeNeural,
    FishAudio,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum TtsTriggerMode {
    CommandOnly,
    #[default]
    AllChat,
    KicksMin,
    RewardMatch,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum TtsEmoteMode {
    /// Los emotes se descartan del texto.
    #[default]
    Skip,
    /// Los emotes se reemplazan por la palabra "emote".
    Cue,
    /// Se lee el nombre del emote.
    Read,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct TtsConfig {
    pub enabled: bool,
    pub provider: TtsProvider,
    pub edge_voice_id: String,
    pub fish_api_key: String,
    pub fish_voice_id: String,
    pub fish_model: String,
    pub trigger_mode: TtsTriggerMode,
    pub command_prefix: String,
    pub min_kicks: u64,
    pub reward_match: String,
    pub min_role: ChatRole,
    pub read_username: bool,
    pub anti_spam: bool,
    pub max_chars: usize,
    pub min_chars: usize,
    pub repeat_window_secs: u64,
    pub emote_mode: TtsEmoteMode,
    pub max_queue_size: usize,
    pub speed: f32,
    pub pitch: i32,
    pub volume: f32,
}

impl Default for TtsConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            provider: TtsProvider::EdgeNeural,
            edge_voice_id: String::from("es-AR-TomasNeural"),
            fish_api_key: String::new(),
            fish_voice_id: String::from("47d00a02c75f47b7877fe925ab66b5f2"),
            fish_model: String::from("s2.1-pro-free"),
            trigger_mode: TtsTriggerMode::AllChat,
            command_prefix: String::from("!tts"),
            min_kicks: 100,
            reward_match: String::new(),
            min_role: ChatRole::Everyone,
            read_username: false,
            anti_spam: true,
            max_chars: 180,
            min_chars: 0,
            repeat_window_secs: 0,
            emote_mode: TtsEmoteMode::Skip,
            max_queue_size: 8,
            speed: 1.0,
            pitch: 0,
            volume: 0.9,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ChatCommand {
    pub id: String,
    pub trigger: String,
    pub aliases: Vec<String>,
    pub response: String,
    pub enabled: bool,
    pub min_role: ChatRole,
    pub global_cooldown_secs: u64,
    pub user_cooldown_secs: u64,
    pub counter: u64,
}

impl Default for ChatCommand {
    fn default() -> Self {
        Self {
            id: uuid::Uuid::new_v4().to_string(),
            trigger: String::from("!hola"),
            aliases: Vec::new(),
            response: String::from("¡Qué onda $(user)! Bienvenido al stream de $(channel)."),
            enabled: true,
            min_role: ChatRole::Everyone,
            global_cooldown_secs: 3,
            user_cooldown_secs: 8,
            counter: 0,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ChatTimer {
    pub id: String,
    pub name: String,
    pub message: String,
    pub enabled: bool,
    pub interval_minutes: u64,
    pub min_chat_lines: u32,
}

impl Default for ChatTimer {
    fn default() -> Self {
        Self {
            id: uuid::Uuid::new_v4().to_string(),
            name: String::from("Redes sociales"),
            message: String::from("¡Seguime en Kick y sumate al Discord del canal!"),
            enabled: false,
            interval_minutes: 15,
            min_chat_lines: 5,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct ChatbotConfig {
    pub enabled: bool,
    pub commands: Vec<ChatCommand>,
    pub timers: Vec<ChatTimer>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct BrbSocialLink {
    pub platform: String,
    pub handle: String,
}

impl Default for BrbSocialLink {
    fn default() -> Self {
        Self {
            platform: String::from("kick"),
            handle: String::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct BrbOverlayConfig {
    pub show_title: bool,
    pub title: String,
    pub subtitle: String,
    pub accent_color: String,
    pub show_socials: bool,
    pub socials: Vec<BrbSocialLink>,
    pub countdown_enabled: bool,
    pub countdown_minutes: u16,
    pub countdown_ends_at: u64,
}

impl Default for BrbOverlayConfig {
    fn default() -> Self {
        Self {
            show_title: true,
            title: String::from("YA EMPEZAMOS"),
            subtitle: String::from("Preparando el stream · En breve arrancamos"),
            accent_color: String::from("#53FC18"),
            show_socials: false,
            socials: vec![
                BrbSocialLink {
                    platform: String::from("kick"),
                    handle: String::new(),
                },
                BrbSocialLink {
                    platform: String::from("instagram"),
                    handle: String::new(),
                },
                BrbSocialLink {
                    platform: String::from("x"),
                    handle: String::new(),
                },
                BrbSocialLink {
                    platform: String::from("youtube"),
                    handle: String::new(),
                },
            ],
            countdown_enabled: false,
            countdown_minutes: 5,
            countdown_ends_at: 0,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct SceneOverlayConfig {
    pub show_alerts: bool,
    pub alerts_position: String,
    pub show_chat: bool,
    pub chat_position: String,
}

impl Default for SceneOverlayConfig {
    fn default() -> Self {
        Self {
            show_alerts: true,
            alerts_position: String::from("top"),
            show_chat: true,
            chat_position: String::from("bottom-left"),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct OverlaysConfig {
    pub chat_theme: String,
    pub chat_font_size: u8,
    pub chat_max_messages: usize,
    pub chat_fade_seconds: u64,
    pub alerts_paused: bool,
    pub brb: BrbOverlayConfig,
    pub scene: SceneOverlayConfig,
}

impl Default for OverlaysConfig {
    fn default() -> Self {
        Self {
            chat_theme: String::from("street"),
            chat_font_size: 16,
            chat_max_messages: 25,
            chat_fade_seconds: 0,
            alerts_paused: false,
            brb: BrbOverlayConfig::default(),
            scene: SceneOverlayConfig::default(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AppConfig {
    pub schema_version: u32,
    pub language: String,
    pub channel_slug: String,
    pub overlay_port: u16,
    pub overlay_token: String,
    pub alerts: Vec<AlertRule>,
    pub tts: TtsConfig,
    pub chatbot: ChatbotConfig,
    pub overlays: OverlaysConfig,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            schema_version: CONFIG_SCHEMA_VERSION,
            language: String::from("es"),
            channel_slug: String::new(),
            overlay_port: DEFAULT_OVERLAY_PORT,
            overlay_token: generate_token(),
            alerts: default_alert_rules(),
            tts: TtsConfig::default(),
            chatbot: ChatbotConfig {
                enabled: true,
                commands: default_commands(),
                timers: vec![ChatTimer::default()],
            },
            overlays: OverlaysConfig::default(),
        }
    }
}

fn generate_token() -> String {
    let mut bytes = [0u8; 24];
    rand::thread_rng().fill_bytes(&mut bytes);
    hex::encode(bytes)
}

fn default_alert_rules() -> Vec<AlertRule> {
    vec![
        AlertRule {
            id: String::from("rule_follow"),
            name: String::from("Nuevo Follow"),
            event_kind: EventKind::Follow,
            title_template: String::from("{user} se sumó al crew"),
            subtitle_template: String::from("Nuevo seguidor en Kick"),
            sound_id: String::from("builtin:kick-pop"),
            accent_color: String::from("#53FC18"),
            order: 1,
            ..Default::default()
        },
        AlertRule {
            id: String::from("rule_sub"),
            name: String::from("Suscripción"),
            event_kind: EventKind::Sub,
            title_template: String::from("{user} se suscribió"),
            subtitle_template: String::from("{months} mes(es) en el canal"),
            sound_id: String::from("builtin:sub-fanfare"),
            animation: AlertAnimation::PopSticker,
            accent_color: String::from("#00E5FF"),
            order: 2,
            ..Default::default()
        },
        AlertRule {
            id: String::from("rule_giftsub"),
            name: String::from("Subs regaladas"),
            event_kind: EventKind::GiftSub,
            min_amount: 1,
            title_template: String::from("{user} regaló {amount} sub(s)"),
            subtitle_template: String::from("¡Aguante la comunidad!"),
            sound_id: String::from("builtin:skate-grind"),
            animation: AlertAnimation::GlitchFlip,
            accent_color: String::from("#53FC18"),
            order: 3,
            ..Default::default()
        },
        AlertRule {
            id: String::from("rule_kicks"),
            name: String::from("Kicks recibidos"),
            event_kind: EventKind::Kicks,
            min_amount: 1,
            title_template: String::from("{user} tiró {amount} Kicks"),
            subtitle_template: String::from("{message}"),
            sound_id: String::from("builtin:chime"),
            animation: AlertAnimation::PopSticker,
            accent_color: String::from("#53FC18"),
            speak_tts: true,
            order: 4,
            ..Default::default()
        },
        AlertRule {
            id: String::from("rule_raid"),
            name: String::from("Raid / Host"),
            event_kind: EventKind::Raid,
            title_template: String::from("{user} cayó con raid"),
            subtitle_template: String::from("{amount} personas entrando al skatepark"),
            sound_id: String::from("builtin:airhorn"),
            animation: AlertAnimation::GlitchFlip,
            accent_color: String::from("#FF3D71"),
            order: 5,
            ..Default::default()
        },
        AlertRule {
            id: String::from("rule_reward"),
            name: String::from("Canje de Puntos"),
            event_kind: EventKind::Reward,
            reward_match: String::from("*"),
            title_template: String::from("{user} canjeó {reward}"),
            subtitle_template: String::from("{message}"),
            sound_id: String::from("builtin:kick-pop"),
            accent_color: String::from("#00E5FF"),
            order: 6,
            ..Default::default()
        },
    ]
}

fn default_commands() -> Vec<ChatCommand> {
    vec![
        ChatCommand {
            id: String::from("cmd_hola"),
            trigger: String::from("!hola"),
            aliases: vec![String::from("!saludo")],
            response: String::from("¡Qué onda $(user)! Bienvenido al stream de $(channel)."),
            ..Default::default()
        },
        ChatCommand {
            id: String::from("cmd_uptime"),
            trigger: String::from("!uptime"),
            aliases: vec![],
            response: String::from("El stream lleva $(uptime) en vivo."),
            ..Default::default()
        },
        ChatCommand {
            id: String::from("cmd_song"),
            trigger: String::from("!song"),
            aliases: vec![String::from("!cancion")],
            response: String::from("Sonando ahora: $(song)"),
            ..Default::default()
        },
    ]
}

#[derive(Debug, Clone)]
pub struct AppPaths {
    pub root: PathBuf,
    pub config_file: PathBuf,
    pub sounds_dir: PathBuf,
    pub media_dir: PathBuf,
    pub tts_cache_dir: PathBuf,
}

impl AppPaths {
    pub fn from_root(root: impl AsRef<Path>) -> AppResult<Self> {
        let root = root.as_ref().to_path_buf();
        let paths = Self {
            config_file: root.join("config.json"),
            sounds_dir: root.join("sounds"),
            media_dir: root.join("media"),
            tts_cache_dir: root.join("tts-cache"),
            root,
        };
        paths.ensure_dirs()?;
        Ok(paths)
    }

    pub fn ensure_dirs(&self) -> AppResult<()> {
        for dir in [
            &self.root,
            &self.sounds_dir,
            &self.media_dir,
            &self.tts_cache_dir,
        ] {
            std::fs::create_dir_all(dir)?;
        }
        Ok(())
    }
}

pub struct ConfigStore {
    paths: AppPaths,
    inner: RwLock<Arc<AppConfig>>,
    write_lock: Mutex<()>,
    dirty: AtomicBool,
}

impl ConfigStore {
    pub fn load(paths: AppPaths) -> AppResult<Self> {
        let mut config = if paths.config_file.exists() {
            let raw = std::fs::read_to_string(&paths.config_file)?;
            match serde_json::from_str::<AppConfig>(&raw) {
                Ok(parsed) => parsed,
                Err(err) => {
                    tracing::error!(error = %err, "config.json corrupto; creando respaldo y usando defaults");
                    let ts = chrono::Utc::now().timestamp();
                    let backup = paths.config_file.with_extension(format!("corrupt.{ts}.bak"));
                    let _ = std::fs::rename(&paths.config_file, backup);
                    AppConfig::default()
                }
            }
        } else {
            AppConfig::default()
        };

        normalize_config(&mut config);
        write_config_atomic(&paths.config_file, &config)?;

        Ok(Self {
            paths,
            inner: RwLock::new(Arc::new(config)),
            write_lock: Mutex::new(()),
            dirty: AtomicBool::new(false),
        })
    }

    pub fn paths(&self) -> &AppPaths {
        &self.paths
    }

    pub async fn snapshot_arc(&self) -> Arc<AppConfig> {
        Arc::clone(&*self.inner.read().await)
    }

    pub async fn snapshot(&self) -> AppConfig {
        (*self.inner.read().await).as_ref().clone()
    }

    async fn persist_locked(&self, next: &AppConfig) -> AppResult<()> {
        let serialized = serde_json::to_string_pretty(next)?;
        let path = self.paths.config_file.clone();
        tokio::task::spawn_blocking(move || write_bytes_atomic(&path, serialized.as_bytes()))
            .await
            .map_err(|err| AppError::Config(format!("failed to persist config: {err}")))??;
        self.dirty.store(false, Ordering::Release);
        Ok(())
    }

    pub async fn replace(&self, mut next: AppConfig) -> AppResult<AppConfig> {
        let _write_guard = self.write_lock.lock().await;
        normalize_config(&mut next);
        self.persist_locked(&next).await?;

        let mut guard = self.inner.write().await;
        *guard = Arc::new(next.clone());
        Ok(next)
    }

    pub async fn update<F>(&self, mutate: F) -> AppResult<AppConfig>
    where
        F: FnOnce(&mut AppConfig),
    {
        let _write_guard = self.write_lock.lock().await;
        let mut draft = (*self.inner.read().await).as_ref().clone();
        mutate(&mut draft);
        normalize_config(&mut draft);
        self.persist_locked(&draft).await?;

        let mut guard = self.inner.write().await;
        *guard = Arc::new(draft.clone());
        Ok(draft)
    }

    pub async fn update_in_memory<F>(&self, mutate: F) -> Arc<AppConfig>
    where
        F: FnOnce(&mut AppConfig),
    {
        let _write_guard = self.write_lock.lock().await;
        let mut draft = (*self.inner.read().await).as_ref().clone();
        mutate(&mut draft);
        normalize_config(&mut draft);
        let arc = Arc::new(draft);
        *self.inner.write().await = Arc::clone(&arc);
        self.dirty.store(true, Ordering::Release);
        arc
    }

    pub async fn flush_if_dirty(&self) -> AppResult<()> {
        if !self.dirty.load(Ordering::Acquire) {
            return Ok(());
        }
        let _write_guard = self.write_lock.lock().await;
        if !self.dirty.load(Ordering::Acquire) {
            return Ok(());
        }
        let current = (*self.inner.read().await).as_ref().clone();
        self.persist_locked(&current).await
    }
}

fn normalize_config(config: &mut AppConfig) {
    if config.schema_version == 0 {
        config.schema_version = CONFIG_SCHEMA_VERSION;
    }
    if config.overlay_token.trim().len() < 16 {
        config.overlay_token = generate_token();
    }
    if config.overlay_port == 0 {
        config.overlay_port = DEFAULT_OVERLAY_PORT;
    }
    config.channel_slug = sanitize_channel_slug(&config.channel_slug);
    if !matches!(config.overlays.scene.alerts_position.as_str(), "top" | "center") {
        config.overlays.scene.alerts_position = String::from("top");
    }
    if !matches!(
        config.overlays.scene.chat_position.as_str(),
        "bottom-left" | "bottom-right" | "top-left" | "top-right"
    ) {
        config.overlays.scene.chat_position = String::from("bottom-left");
    }
    config.tts.max_chars = config.tts.max_chars.clamp(20, 500);
    config.tts.min_chars = config.tts.min_chars.clamp(0, 500);
    config.tts.repeat_window_secs = config.tts.repeat_window_secs.clamp(0, 600);
    config.tts.max_queue_size = config.tts.max_queue_size.clamp(1, 50);
    config.tts.speed = config.tts.speed.clamp(0.5, 2.0);
    config.tts.pitch = config.tts.pitch.clamp(-50, 50);
    config.tts.volume = config.tts.volume.clamp(0.0, 1.0);
    for cmd in &mut config.chatbot.commands {
        cmd.trigger = normalize_command_trigger(&cmd.trigger);
        for alias in &mut cmd.aliases {
            *alias = normalize_command_trigger(alias);
        }
        cmd.aliases.retain(|alias| !alias.is_empty() && alias != &cmd.trigger);
        let mut seen = std::collections::HashSet::new();
        cmd.aliases.retain(|alias| seen.insert(alias.clone()));
    }
}

fn normalize_command_trigger(raw: &str) -> String {
    let trimmed = raw.trim().to_lowercase();
    if trimmed.is_empty() || trimmed.starts_with('!') {
        trimmed
    } else {
        format!("!{trimmed}")
    }
}

pub fn sanitize_channel_slug(raw: &str) -> String {
    let mut cleaned = raw.trim().to_ascii_lowercase();
    for prefix in ["https://", "http://", "www.", "kick.com/"] {
        if let Some(rest) = cleaned.strip_prefix(prefix) {
            cleaned = rest.to_string();
        }
    }
    let cleaned = cleaned.trim_start_matches(['@', '/']);
    cleaned
        .split(['/', '?', '#'])
        .next()
        .unwrap_or("")
        .chars()
        .filter(|ch| ch.is_ascii_alphanumeric() || *ch == '_' || *ch == '-')
        .take(64)
        .collect()
}

pub fn sanitize_asset_filename(original: &str) -> String {
    let stem = Path::new(original)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("asset");
    let cleaned: String = stem
        .chars()
        .map(|ch| {
            if ch.is_ascii_alphanumeric() || ch == '.' || ch == '-' || ch == '_' {
                ch
            } else {
                '_'
            }
        })
        .collect();
    if cleaned.is_empty() || cleaned.starts_with('.') {
        format!("asset_{cleaned}")
    } else {
        cleaned
    }
}

fn write_config_atomic(path: &Path, config: &AppConfig) -> AppResult<()> {
    let json = serde_json::to_string_pretty(config)?;
    write_bytes_atomic(path, json.as_bytes())
}

pub fn write_bytes_atomic(path: &Path, bytes: &[u8]) -> AppResult<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let tmp = path.with_extension(format!("{}.tmp", uuid::Uuid::new_v4().simple()));
    std::fs::write(&tmp, bytes)?;
    let mut last_err = None;
    for attempt in 0..3 {
        match std::fs::rename(&tmp, path) {
            Ok(()) => return Ok(()),
            Err(err) => {
                last_err = Some(err);
                if attempt < 2 {
                    std::thread::sleep(std::time::Duration::from_millis(20));
                }
            }
        }
    }
    let _ = std::fs::remove_file(&tmp);
    Err(AppError::Io(last_err.expect("rename error")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitize_channel_slug_extracts_clean_lowercase_handle() {
        assert_eq!(
            sanitize_channel_slug("https://kick.com/WestCOL?ref=1"),
            "westcol"
        );
        assert_eq!(sanitize_channel_slug("  @Alvaro_99/about "), "alvaro_99");
        assert_eq!(sanitize_channel_slug("kick.com/tomas-kj4"), "tomas-kj4");
        assert_eq!(
            sanitize_channel_slug("HTTPS://WWW.KICK.COM/Tomas-kj4?tab=about"),
            "tomas-kj4"
        );
        assert_eq!(sanitize_channel_slug("Tomas_kj4"), "tomas_kj4");
        assert_eq!(sanitize_channel_slug("invalid!$handle"), "invalidhandle");
    }

    #[tokio::test]
    async fn config_store_creates_and_persists_atomically() {
        let dir = tempfile::tempdir().expect("tempdir");
        let paths = AppPaths::from_root(dir.path()).expect("paths");
        let store = ConfigStore::load(paths.clone()).expect("load");

        let updated = store
            .update(|cfg| {
                cfg.channel_slug = String::from("https://kick.com/ElSpreen");
                cfg.tts.max_chars = 999;
            })
            .await
            .expect("update");

        assert_eq!(updated.channel_slug, "elspreen");
        assert_eq!(updated.tts.max_chars, 500);

        let reloaded = ConfigStore::load(paths).expect("reload");
        assert_eq!(reloaded.snapshot().await.channel_slug, "elspreen");
    }

    #[test]
    fn v1_4_0_config_with_removed_sections_still_loads() {
        // Config real de la 1.4.0: trae secciones que la 1.5.0 ya no usa y
        // "provider": "webSpeech", que debe caer en Edge Neural.
        let raw = r##"{
          "schemaVersion": 1,
          "language": "es",
          "channelSlug": "alvaro",
          "overlayPort": 3877,
          "overlayToken": "0123456789abcdef0123456789abcdef",
          "writeLabelFiles": true,
          "pusherKey": "34bf7a0ff419a2a775b9",
          "pusherCluster": "us2",
          "alerts": [],
          "tts": {
            "enabled": true,
            "provider": "webSpeech",
            "outputTarget": "auto",
            "edgeVoiceId": "es-AR-TomasNeural",
            "fishApiKey": "",
            "fishVoiceId": "voz",
            "fishModel": "s2.1-pro-free",
            "triggerMode": "allChat",
            "commandPrefix": "!tts",
            "minKicks": 100,
            "rewardMatch": "",
            "minRole": "everyone",
            "readUsername": false,
            "antiSpam": true,
            "maxChars": 180,
            "minChars": 0,
            "repeatWindowSecs": 0,
            "emoteMode": "skip",
            "maxQueueSize": 8,
            "speed": 1.0,
            "pitch": 0,
            "volume": 0.9
          },
          "chatbot": { "enabled": true, "commands": [], "timers": [] },
          "automod": { "enabled": true, "bannedWords": ["spam"] },
          "overlays": {
            "chatTheme": "street",
            "goals": { "followers": { "title": "Meta", "current": 0, "target": 100, "accentColor": "#53FC18" } },
            "brb": {}
          },
          "music": { "smtcEnabled": true, "requestsEnabled": true }
        }"##;
        let cfg: AppConfig = serde_json::from_str(raw).expect("v1.4.0 config must load");
        assert_eq!(cfg.tts.provider, TtsProvider::EdgeNeural);
        assert_eq!(cfg.channel_slug, "alvaro");
        assert_eq!(cfg.overlays.chat_theme, "street");
        assert_eq!(cfg.tts.volume, 0.9);
    }

    #[tokio::test]
    async fn saving_one_section_does_not_reset_the_others() {
        let dir = tempfile::tempdir().expect("tempdir");
        let paths = AppPaths::from_root(dir.path()).expect("paths");
        let store = ConfigStore::load(paths.clone()).expect("load");

        store
            .update(|cfg| {
                cfg.channel_slug = String::from("canal-fijo");
                cfg.overlays.chat_font_size = 21;
                cfg.tts.edge_voice_id = String::from("voz-fija");
            })
            .await
            .expect("seed");
        let before = store.snapshot().await;

        // Guardar solo alertas no debe tocar TTS, chatbot ni overlays.
        store
            .update(|cfg| cfg.alerts.clear())
            .await
            .expect("alerts");
        let after_alerts = store.snapshot().await;
        assert!(after_alerts.alerts.is_empty());
        assert_eq!(after_alerts.tts.edge_voice_id, before.tts.edge_voice_id);
        assert_eq!(after_alerts.chatbot.commands.len(), before.chatbot.commands.len());
        assert_eq!(after_alerts.overlays.chat_font_size, 21);
        assert_eq!(after_alerts.channel_slug, "canal-fijo");

        // Guardar solo TTS no debe reponer las alertas ni cambiar el tema.
        let mut tts = after_alerts.tts.clone();
        tts.volume = 0.25;
        store
            .update(|cfg| cfg.tts = tts.clone())
            .await
            .expect("tts");
        let after_tts = store.snapshot().await;
        assert_eq!(after_tts.tts.volume, 0.25);
        assert!(after_tts.alerts.is_empty());
        assert_eq!(after_tts.overlays.chat_font_size, 21);
    }

    #[test]
    fn normalize_caps_tts_queue_and_prefixes_chat_commands() {
        let mut cfg = AppConfig::default();
        cfg.tts.max_queue_size = 50;
        cfg.chatbot.commands = vec![ChatCommand {
            trigger: String::from("hola"),
            aliases: vec![String::from("saludo"), String::from("hola")],
            ..Default::default()
        }];
        normalize_config(&mut cfg);
        assert_eq!(cfg.tts.max_queue_size, 50);
        assert_eq!(cfg.chatbot.commands[0].trigger, "!hola");
        assert_eq!(cfg.chatbot.commands[0].aliases, vec![String::from("!saludo")]);
    }
}
