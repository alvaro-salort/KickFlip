pub mod cache;
pub mod edge_tts;
pub mod fish_audio;

use crate::alerts::reward_matches;
use crate::config::{TtsConfig, TtsEmoteMode, TtsProvider, TtsTriggerMode};
use crate::events::{EventKind, KickEvent};
use cache::TtsAudioCache;
use chrono::{DateTime, Utc};
use edge_tts::{curated_edge_voices, EdgeTtsClient};
use fish_audio::{FishAudioClient, VoiceInfo};
use regex::Regex;
use serde::Serialize;
use std::collections::{HashSet, VecDeque};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};
use tokio::sync::{Mutex, Notify};

const MAX_SEEN_IDS: usize = 2000;
const STALE_CHAT_SECS: i64 = 20;
const MAX_RECENT_TEXTS: usize = 64;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TtsQueueItem {
    pub id: String,
    pub msg_id: String,
    pub username: String,
    pub text: String,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TtsPlayPayload {
    pub id: String,
    pub text: String,
    pub username: String,
    pub audio_url: String,
    pub volume: f32,
    pub speed: f32,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TtsStatus {
    pub muted: bool,
    pub queue: Vec<TtsQueueItem>,
}

pub struct TtsQueue {
    cache: TtsAudioCache,
    fish: FishAudioClient,
    edge: EdgeTtsClient,
    items: Mutex<VecDeque<TtsQueueItem>>,
    seen: Mutex<VecDeque<String>>,
    seen_set: Mutex<HashSet<String>>,
    recent_texts: Mutex<VecDeque<(String, Instant)>>,
    muted: AtomicBool,
    notify: Arc<Notify>,
}

impl TtsQueue {
    pub fn new(cache_dir: PathBuf) -> Self {
        Self {
            cache: TtsAudioCache::new(cache_dir),
            fish: FishAudioClient::new(),
            edge: EdgeTtsClient::new(),
            items: Mutex::new(VecDeque::new()),
            seen: Mutex::new(VecDeque::new()),
            seen_set: Mutex::new(HashSet::new()),
            recent_texts: Mutex::new(VecDeque::new()),
            muted: AtomicBool::new(false),
            notify: Arc::new(Notify::new()),
        }
    }

    pub fn is_muted(&self) -> bool {
        self.muted.load(Ordering::Acquire)
    }

    pub async fn wait_for_item(&self) {
        if !self.items.lock().await.is_empty() {
            return;
        }
        self.notify.notified().await;
    }

    pub fn fish_client(&self) -> &FishAudioClient {
        &self.fish
    }

    pub async fn clear_cache(&self) {
        self.cache.clear().await;
    }

    pub async fn list_voices(
        &self,
        provider: TtsProvider,
        api_key: &str,
        query: &str,
        language: &str,
    ) -> Vec<VoiceInfo> {
        match provider {
            TtsProvider::EdgeNeural => {
                let q = query.trim().to_ascii_lowercase();
                let lang = language.trim().to_ascii_lowercase();
                curated_edge_voices()
                    .into_iter()
                    .filter(|v| {
                        (q.is_empty()
                            || v.name.to_ascii_lowercase().contains(&q)
                            || v.id.to_ascii_lowercase().contains(&q))
                            && (lang.is_empty()
                                || v.languages.iter().any(|l| l.eq_ignore_ascii_case(&lang)))
                    })
                    .collect()
            }
            TtsProvider::FishAudio => {
                // shortcut: Fish Audio pinned to Spanish ("es") until multi-language UI & localized test phrases are added
                let effective_lang = if language.trim().is_empty() {
                    "es"
                } else {
                    language
                };
                self.fish.search_voices(api_key, query, effective_lang).await
            }
        }
    }

    pub async fn status(&self) -> TtsStatus {
        let muted = self.is_muted();
        let queue = self.items.lock().await.iter().cloned().collect();
        TtsStatus { muted, queue }
    }

    pub async fn set_muted(&self, muted: bool) -> TtsStatus {
        self.muted.store(muted, Ordering::Release);
        self.status().await
    }

    pub async fn clear_queue(&self) -> TtsStatus {
        self.items.lock().await.clear();
        self.status().await
    }

    pub async fn enqueue_from_event(&self, event: &KickEvent, cfg: &TtsConfig) -> Option<TtsQueueItem> {
        if !cfg.enabled || self.is_muted() {
            return None;
        }
        let raw_text = extract_trigger_text(event, cfg)?;
        if !event.test && !self.mark_seen(&event.id).await {
            return None;
        }

        let clean = filter_tts_text_with(&raw_text, cfg.anti_spam, cfg.max_chars, cfg.emote_mode);
        if clean.is_empty() {
            return None;
        }
        if cfg.min_chars > 0 && clean.chars().count() < cfg.min_chars {
            return None;
        }
        if event.kind == EventKind::Chat
            && cfg.repeat_window_secs > 0
            && self
                .is_repeat_text(&clean, Duration::from_secs(cfg.repeat_window_secs))
                .await
        {
            return None;
        }
        let spoken = if cfg.read_username && !event.user.display_name.is_empty() {
            format!("{}: {}", event.user.display_name, clean)
        } else {
            clean
        };

        let item = TtsQueueItem {
            id: uuid::Uuid::new_v4().to_string(),
            msg_id: event.id.clone(),
            username: event.user.display_name.clone(),
            text: spoken,
            created_at: Utc::now(),
        };

        let mut q = self.items.lock().await;
        while q.len() >= cfg.max_queue_size.max(1) {
            q.pop_front();
        }
        q.push_back(item.clone());
        drop(q);
        self.notify.notify_one();
        Some(item)
    }

    pub async fn pop_next_fresh(&self) -> Option<TtsQueueItem> {
        let mut q = self.items.lock().await;
        while let Some(item) = q.pop_front() {
            let age = (Utc::now() - item.created_at).num_seconds();
            if age <= STALE_CHAT_SECS {
                return Some(item);
            }
        }
        None
    }

    pub async fn synthesize_item(
        &self,
        item: &TtsQueueItem,
        cfg: &TtsConfig,
    ) -> Result<Vec<u8>, String> {
        let (provider_name, voice, model) = match cfg.provider {
            TtsProvider::EdgeNeural => ("edge", cfg.edge_voice_id.as_str(), ""),
            TtsProvider::FishAudio => ("fish", cfg.fish_voice_id.as_str(), cfg.fish_model.as_str()),
        };

        let key = TtsAudioCache::build_key(
            provider_name,
            voice,
            model,
            cfg.speed,
            cfg.pitch,
            &item.text,
        );
        if let Some(hit) = self.cache.get(&key).await {
            return Ok(hit);
        }

        let bytes = match cfg.provider {
            TtsProvider::EdgeNeural => self
                .edge
                .synthesize(voice, cfg.speed, cfg.pitch, &item.text)
                .await
                .map_err(|e| e.to_string())?,
            TtsProvider::FishAudio => self
                .fish
                .synthesize(&cfg.fish_api_key, voice, model, cfg.speed, &item.text)
                .await
                .map_err(|e| e.to_string())?,
        };

        self.cache.put(&key, &bytes).await;
        Ok(bytes)
    }

    pub async fn enqueue_raw(&self, username: &str, text: &str, cfg: &TtsConfig) -> Option<TtsQueueItem> {
        if !cfg.enabled || self.is_muted() {
            return None;
        }
        let clean = filter_tts_text(text, false, cfg.max_chars);
        if clean.is_empty() {
            return None;
        }
        let item = TtsQueueItem {
            id: uuid::Uuid::new_v4().to_string(),
            msg_id: String::new(),
            username: username.to_string(),
            text: clean,
            created_at: Utc::now(),
        };
        let mut q = self.items.lock().await;
        while q.len() >= cfg.max_queue_size.max(1) {
            q.pop_front();
        }
        q.push_back(item.clone());
        drop(q);
        self.notify.notify_one();
        Some(item)
    }

    async fn mark_seen(&self, id: &str) -> bool {
        if id.is_empty() {
            return true;
        }
        let mut set = self.seen_set.lock().await;
        if set.contains(id) {
            return false;
        }
        let mut order = self.seen.lock().await;
        while order.len() >= MAX_SEEN_IDS {
            if let Some(oldest) = order.pop_front() {
                set.remove(&oldest);
            }
        }
        order.push_back(id.to_string());
        set.insert(id.to_string());
        true
    }

    /// Ventana de mensajes repetidos: cinco personas escribiendo "jajaja" se
    /// leen una sola vez.
    async fn is_repeat_text(&self, text: &str, window: Duration) -> bool {
        let key = text.to_lowercase();
        let now = Instant::now();
        let mut recent = self.recent_texts.lock().await;
        recent.retain(|(_, at)| now.duration_since(*at) < window);
        if recent.iter().any(|(seen, _)| *seen == key) {
            return true;
        }
        while recent.len() >= MAX_RECENT_TEXTS {
            recent.pop_front();
        }
        recent.push_back((key, now));
        false
    }
}

pub fn extract_trigger_text(event: &KickEvent, cfg: &TtsConfig) -> Option<String> {
    match cfg.trigger_mode {
        TtsTriggerMode::AllChat => {
            if event.kind == EventKind::Chat && event.user.has_at_least(cfg.min_role) {
                Some(event.message.clone())
            } else {
                None
            }
        }
        TtsTriggerMode::CommandOnly => {
            if event.kind != EventKind::Chat || !event.user.has_at_least(cfg.min_role) {
                return None;
            }
            let prefix = cfg.command_prefix.trim();
            if prefix.is_empty() {
                return None;
            }
            // Se separa por whitespace en vez de cortar por longitud de bytes:
            // to_lowercase() puede cambiar el tamaño del prefijo y provocar panic.
            let trimmed = event.message.trim();
            let (first, rest) = trimmed.split_once(char::is_whitespace)?;
            if first.to_lowercase() == prefix.to_lowercase() {
                Some(rest.trim().to_string())
            } else {
                None
            }
        }
        TtsTriggerMode::KicksMin => {
            if event.kind == EventKind::Kicks && event.amount >= cfg.min_kicks {
                Some(event.message.clone())
            } else {
                None
            }
        }
        TtsTriggerMode::RewardMatch => {
            if event.kind == EventKind::Reward
                && reward_matches(&cfg.reward_match, &event.reward_title, &event.reward_id)
            {
                Some(event.message.clone())
            } else {
                None
            }
        }
    }
}

pub fn filter_tts_text(raw: &str, anti_spam: bool, max_chars: usize) -> String {
    filter_tts_text_with(raw, anti_spam, max_chars, TtsEmoteMode::Skip)
}

/// Igual que `filter_tts_text` pero respetando qué hacer con los emotes:
/// omitirlos, decir "emote" (cue) o leer su nombre.
pub fn filter_tts_text_with(
    raw: &str,
    anti_spam: bool,
    max_chars: usize,
    emote_mode: TtsEmoteMode,
) -> String {
    let (mut text, had_emote) = strip_emotes_and_urls(raw, emote_mode);
    if anti_spam {
        let trimmed = text.trim();
        if trimmed.starts_with('!') || trimmed.starts_with('/') || trimmed.starts_with('.') {
            return String::new();
        }
        text = collapse_repeated_chars(&text);
        if !text.chars().any(char::is_alphanumeric) && !had_emote {
            return String::new();
        }
    }
    let mut text = text.trim().to_string();
    if emote_mode == TtsEmoteMode::Cue && had_emote {
        text = if text.is_empty() {
            String::from("emote")
        } else {
            format!("{text} emote")
        };
    }
    let limit = max_chars.clamp(20, 500);
    text.chars().take(limit).collect()
}

fn strip_emotes_and_urls(raw: &str, mode: TtsEmoteMode) -> (String, bool) {
    static EMOTE_RE: OnceLock<Regex> = OnceLock::new();
    static URL_RE: OnceLock<Regex> = OnceLock::new();
    // El segundo grupo es el nombre del emote, para poder leerlo en modo Read.
    let emote_re = EMOTE_RE.get_or_init(|| {
        Regex::new(r"\[emote:\d+:([^\]]+)\]").expect("emote regex")
    });
    let url_re = URL_RE.get_or_init(|| Regex::new(r"https?://\S+").expect("url regex"));

    let mut had_emote = emote_re.is_match(raw);
    let no_emotes = match mode {
        TtsEmoteMode::Skip | TtsEmoteMode::Cue => emote_re.replace_all(raw, " "),
        TtsEmoteMode::Read => emote_re.replace_all(raw, |caps: &regex::Captures<'_>| {
            had_emote = true;
            caps.get(1).map(|m| m.as_str().to_string()).unwrap_or_default()
        }),
    };
    let no_urls = url_re.replace_all(&no_emotes, "");
    (
        no_urls.split_whitespace().collect::<Vec<_>>().join(" "),
        had_emote,
    )
}

fn collapse_repeated_chars(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut prev: Option<char> = None;
    let mut streak = 0u32;
    for ch in raw.chars() {
        if Some(ch) == prev {
            streak += 1;
            if streak <= 2 {
                out.push(ch);
            }
        } else {
            prev = Some(ch);
            streak = 1;
            out.push(ch);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::events::{ChatRole, ChatUser};

    #[test]
    fn test_events_do_not_bypass_the_trigger_mode() {
        let command_only = TtsConfig {
            trigger_mode: TtsTriggerMode::CommandOnly,
            command_prefix: String::from("!tts"),
            ..Default::default()
        };
        let test_event = KickEvent {
            kind: EventKind::Chat,
            message: String::from("¡Buen kickflip en vivo!"),
            test: true,
            ..Default::default()
        };
        // Antes se leía igual: la prueba de alerta sonaba aunque la regla tuviera TTS apagado.
        assert!(extract_trigger_text(&test_event, &command_only).is_none());

        let kicks_min = TtsConfig {
            trigger_mode: TtsTriggerMode::KicksMin,
            min_kicks: 100,
            ..Default::default()
        };
        assert!(extract_trigger_text(&test_event, &kicks_min).is_none());

        let all_chat = TtsConfig {
            trigger_mode: TtsTriggerMode::AllChat,
            ..Default::default()
        };
        assert_eq!(
            extract_trigger_text(&test_event, &all_chat).as_deref(),
            Some("¡Buen kickflip en vivo!")
        );
    }

    #[test]
    fn command_prefix_with_multibyte_utf8_does_not_panic() {
        // "¡" ocupa 2 bytes; el corte por longitud de bytes podía caer a mitad de carácter.
        let cfg = TtsConfig {
            trigger_mode: TtsTriggerMode::CommandOnly,
            command_prefix: String::from("¡hola"),
            ..Default::default()
        };
        let event = KickEvent {
            kind: EventKind::Chat,
            message: String::from("¡HOLA amigos"),
            ..Default::default()
        };
        assert_eq!(
            extract_trigger_text(&event, &cfg).as_deref(),
            Some("amigos")
        );
        let no_separator = KickEvent {
            kind: EventKind::Chat,
            message: String::from("¡HOLAamigos"),
            ..Default::default()
        };
        assert!(extract_trigger_text(&no_separator, &cfg).is_none());
    }

    #[test]
    fn filter_tts_text_strips_urls_emotes_and_spam_repeats() {
        let cleaned = filter_tts_text(
            "holaaaaaa [emote:12:Pog] mirá https://kick.com/algo",
            true,
            120,
        );
        assert_eq!(cleaned, "holaa mirá");
        assert_eq!(filter_tts_text("!skip", true, 120), "");
        assert_eq!(filter_tts_text("!!!!", true, 120), "");
    }

    #[test]
    fn emote_modes_skip_cue_and_read() {
        let msg = "hola [emote:12:Pog] qué tal";
        assert_eq!(
            filter_tts_text_with(msg, true, 120, TtsEmoteMode::Skip),
            "hola qué tal"
        );
        assert_eq!(
            filter_tts_text_with(msg, true, 120, TtsEmoteMode::Cue),
            "hola qué tal emote"
        );
        assert_eq!(
            filter_tts_text_with(msg, true, 120, TtsEmoteMode::Read),
            "hola Pog qué tal"
        );
        // Un mensaje hecho solo de emotes: en Cue se dice "emote", en Skip no se lee.
        assert_eq!(
            filter_tts_text_with("[emote:1:Pog]", true, 120, TtsEmoteMode::Cue),
            "emote"
        );
        assert_eq!(filter_tts_text_with("[emote:1:Pog]", true, 120, TtsEmoteMode::Skip), "");
    }

    #[tokio::test]
    async fn command_trigger_extracts_tts_body_and_respects_role() {
        let dir = tempfile::tempdir().expect("tempdir");
        let queue = TtsQueue::new(dir.path().to_path_buf());
        let cfg = TtsConfig {
            trigger_mode: TtsTriggerMode::CommandOnly,
            command_prefix: String::from("!tts"),
            min_role: ChatRole::Subscriber,
            read_username: false,
            ..Default::default()
        };

        let non_sub = KickEvent {
            kind: EventKind::Chat,
            user: ChatUser {
                username: String::from("pleb"),
                roles: vec![ChatRole::Everyone],
                ..Default::default()
            },
            message: String::from("!tts hola"),
            ..Default::default()
        };
        assert!(queue.enqueue_from_event(&non_sub, &cfg).await.is_none());

        let sub = KickEvent {
            kind: EventKind::Chat,
            user: ChatUser {
                username: String::from("sub1"),
                display_name: String::from("Sub1"),
                roles: vec![ChatRole::Subscriber],
                ..Default::default()
            },
            message: String::from("!tts aguante el skate"),
            ..Default::default()
        };
        let queued = queue.enqueue_from_event(&sub, &cfg).await.expect("queued");
        assert_eq!(queued.text, "aguante el skate");

        // Short messages and multi-byte emojis in CommandOnly must return None without panicking
        let short_msg = KickEvent {
            kind: EventKind::Chat,
            user: ChatUser {
                username: String::from("sub1"),
                roles: vec![ChatRole::Subscriber],
                ..Default::default()
            },
            message: String::from("gg"),
            ..Default::default()
        };
        assert!(queue.enqueue_from_event(&short_msg, &cfg).await.is_none());

        let emoji_msg = KickEvent {
            kind: EventKind::Chat,
            user: ChatUser {
                username: String::from("sub1"),
                roles: vec![ChatRole::Subscriber],
                ..Default::default()
            },
            message: String::from("🔥💯🚀"),
            ..Default::default()
        };
        assert!(queue.enqueue_from_event(&emoji_msg, &cfg).await.is_none());
    }

    #[tokio::test]
    async fn raw_alerts_respect_global_tts_switch() {
        let dir = tempfile::tempdir().expect("tempdir");
        let queue = TtsQueue::new(dir.path().to_path_buf());
        let cfg = TtsConfig {
            enabled: false,
            ..Default::default()
        };
        assert!(queue.enqueue_raw("streamer", "alerta", &cfg).await.is_none());
    }
}
