use crate::config::{AutoModConfig, AutoModRuleConfig, ModActionKind};
use crate::events::{EventKind, KickEvent};
use chrono::{DateTime, Utc};
use regex::Regex;
use serde::Serialize;
use std::collections::{HashMap, VecDeque};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

const MAX_LOG_ITEMS: usize = 100;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModDecision {
    pub action: ModActionKind,
    pub timeout_seconds: u64,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModLogEntry {
    pub id: String,
    pub username: String,
    pub message: String,
    pub reason: String,
    pub action: ModActionKind,
    pub timeout_seconds: u64,
    pub timestamp: DateTime<Utc>,
}

pub struct AutoMod {
    permits: HashMap<String, Instant>,
    recent_msgs: HashMap<String, (String, u32, Instant)>,
    logs: VecDeque<ModLogEntry>,
    cached_words_src: Vec<String>,
    compiled_regexes: Vec<(String, Regex)>,
    compiled_plain_words: Vec<(String, String)>,
}

impl Default for AutoMod {
    fn default() -> Self {
        Self::new()
    }
}

impl AutoMod {
    pub fn new() -> Self {
        Self {
            permits: HashMap::new(),
            recent_msgs: HashMap::new(),
            logs: VecDeque::new(),
            cached_words_src: Vec::new(),
            compiled_regexes: Vec::new(),
            compiled_plain_words: Vec::new(),
        }
    }

    pub fn permit_user(&mut self, username: &str, seconds: u64) {
        let key = username.trim().trim_start_matches('@').to_ascii_lowercase();
        if !key.is_empty() {
            let now = Instant::now();
            if self.permits.len() > 500 {
                self.permits.retain(|_, until| *until >= now);
            }
            self.permits
                .insert(key, now + Duration::from_secs(seconds.clamp(10, 600)));
        }
    }

    pub fn logs(&self) -> Vec<ModLogEntry> {
        self.logs.iter().cloned().collect()
    }

    pub fn evaluate(&mut self, cfg: &AutoModConfig, event: &KickEvent) -> Option<ModDecision> {
        if !cfg.enabled || event.kind != EventKind::Chat || event.test {
            return None;
        }
        if event.user.has_at_least(cfg.exempt_role) {
            return None;
        }
        let msg = event.message.trim();
        if msg.is_empty() {
            return None;
        }

        if cfg.banned_words_rule.enabled {
            self.sync_word_cache(&cfg.banned_words);
            if let Some(word) = self.matches_banned_word(msg) {
                return Some(self.record(event, &cfg.banned_words_rule, format!("Palabra prohibida: {word}")));
            }
        }

        if cfg.anti_links_rule.enabled
            && has_blocked_link(msg, &cfg.allowed_domains)
            && !self.consume_if_permitted(&event.user.username)
        {
            return Some(self.record(event, &cfg.anti_links_rule, String::from("Enlace no permitido")));
        }

        let clean_text = strip_kick_emotes(msg);
        if cfg.anti_caps_rule.enabled
            && is_excessive_caps(&clean_text, cfg.caps_min_length, cfg.caps_max_percent)
        {
            return Some(self.record(event, &cfg.anti_caps_rule, String::from("Exceso de mayúsculas")));
        }

        if cfg.anti_spam_rule.enabled
            && (has_excessive_repeats_or_symbols(&clean_text, cfg.max_repeated_chars, cfg.max_symbols)
                || self.is_duplicate_spam(&event.user.username, msg))
        {
            return Some(self.record(event, &cfg.anti_spam_rule, String::from("Spam / repetición")));
        }

        None
    }

    fn consume_if_permitted(&mut self, username: &str) -> bool {
        let key = username.to_ascii_lowercase();
        let Some(until) = self.permits.get(&key).copied() else {
            return false;
        };
        if Instant::now() <= until {
            self.permits.remove(&key);
            true
        } else {
            self.permits.remove(&key);
            false
        }
    }

    fn is_duplicate_spam(&mut self, username: &str, msg: &str) -> bool {
        let key = username.to_ascii_lowercase();
        let norm = msg.to_lowercase();
        let now = Instant::now();
        if self.recent_msgs.len() > 500 && !self.recent_msgs.contains_key(&key) {
            self.recent_msgs
                .retain(|_, (_, _, ts)| now.duration_since(*ts) <= Duration::from_secs(25));
        }
        let entry = self.recent_msgs.entry(key).or_insert((norm.clone(), 0, now));
        if entry.0 == norm && now.duration_since(entry.2) <= Duration::from_secs(20) {
            entry.1 += 1;
            entry.2 = now;
            return entry.1 >= 3;
        }
        *entry = (norm, 1, now);
        false
    }

    fn sync_word_cache(&mut self, words: &[String]) {
        if self.cached_words_src == words {
            return;
        }
        self.cached_words_src = words.to_vec();
        self.compiled_regexes.clear();
        self.compiled_plain_words.clear();
        for raw in words {
            let term = raw.trim();
            if term.is_empty() {
                continue;
            }
            if let Some(pattern) = term.strip_prefix("regex:") {
                if let Ok(re) = Regex::new(pattern) {
                    self.compiled_regexes.push((term.to_string(), re));
                }
            } else {
                self.compiled_plain_words
                    .push((term.to_string(), term.to_lowercase()));
            }
        }
    }

    fn matches_banned_word(&self, msg: &str) -> Option<String> {
        let lower = msg.to_lowercase();
        for (raw, pat) in &self.compiled_plain_words {
            if lower.contains(pat) {
                return Some(raw.clone());
            }
        }
        for (raw, re) in &self.compiled_regexes {
            if re.is_match(msg) {
                return Some(raw.clone());
            }
        }
        None
    }

    fn record(&mut self, event: &KickEvent, rule: &AutoModRuleConfig, reason: String) -> ModDecision {
        while self.logs.len() >= MAX_LOG_ITEMS {
            self.logs.pop_back();
        }
        self.logs.push_front(ModLogEntry {
            id: uuid::Uuid::new_v4().to_string(),
            username: event.user.display_name.clone(),
            message: event.message.chars().take(160).collect(),
            reason: reason.clone(),
            action: rule.action,
            timeout_seconds: rule.timeout_seconds,
            timestamp: Utc::now(),
        });
        ModDecision {
            action: rule.action,
            timeout_seconds: rule.timeout_seconds,
            reason,
        }
    }
}

fn strip_kick_emotes(msg: &str) -> std::borrow::Cow<'_, str> {
    static EMOTE_RE: OnceLock<Regex> = OnceLock::new();
    let re = EMOTE_RE.get_or_init(|| Regex::new(r"\[emote:\d+:[^\]]+\]").expect("emote regex"));
    re.replace_all(msg, "")
}

fn has_blocked_link(msg: &str, allowed_domains: &[String]) -> bool {
    static EXPLICIT_URL_RE: OnceLock<Regex> = OnceLock::new();
    static BARE_DOMAIN_RE: OnceLock<Regex> = OnceLock::new();

    let explicit_re = EXPLICIT_URL_RE.get_or_init(|| {
        Regex::new(r"(?i)(?:https?://|www\.)([a-z0-9-]+(?:\.[a-z0-9-]+)+)").expect("explicit url regex")
    });
    let bare_re = BARE_DOMAIN_RE.get_or_init(|| {
        Regex::new(
            r"(?i)\b([a-z0-9-]+(?:\.[a-z0-9-]+)*\.(?:com|net|org|io|gg|tv|xyz|me|co|es|ar|br|mx|cl|tv|live|stream|app|dev|site|shop|store|club|info|biz|ai|ly|to|cc))(?:/\S*)?\b",
        )
        .expect("bare domain regex")
    });

    for re in [explicit_re, bare_re] {
        for caps in re.captures_iter(msg) {
            let Some(domain) = caps.get(1).map(|m| m.as_str().trim_start_matches("www.").to_ascii_lowercase()) else {
                continue;
            };
            let is_allowed = allowed_domains.iter().any(|allowed| {
                let clean = allowed.trim().trim_start_matches("www.").to_ascii_lowercase();
                !clean.is_empty() && (domain == clean || domain.ends_with(&format!(".{clean}")))
            });
            if !is_allowed {
                return true;
            }
        }
    }
    false
}

fn is_excessive_caps(msg: &str, min_len: usize, max_percent: u8) -> bool {
    let letters: Vec<char> = msg.chars().filter(|c| c.is_alphabetic()).collect();
    if letters.len() < min_len.max(4) {
        return false;
    }
    let upper = letters.iter().filter(|c| c.is_uppercase()).count();
    let pct = (upper * 100) / letters.len();
    pct > usize::from(max_percent)
}

fn has_excessive_repeats_or_symbols(msg: &str, max_repeated: usize, max_symbols: usize) -> bool {
    let mut streak = 0usize;
    let mut prev: Option<char> = None;
    let mut symbols = 0usize;
    for ch in msg.chars() {
        if !ch.is_alphanumeric() && !ch.is_whitespace() {
            symbols += 1;
        }
        if Some(ch) == prev {
            streak += 1;
            if streak > max_repeated.max(4) {
                return true;
            }
        } else {
            prev = Some(ch);
            streak = 1;
        }
    }
    symbols > max_symbols.max(5)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::events::{ChatRole, ChatUser};

    #[test]
    fn automod_blocks_links_unless_permitted_or_whitelisted() {
        let mut mod_engine = AutoMod::new();
        let mut cfg = AutoModConfig::default();
        cfg.anti_links_rule.enabled = true;

        let link_ev = KickEvent {
            kind: EventKind::Chat,
            user: ChatUser {
                username: String::from("viewer"),
                roles: vec![ChatRole::Everyone],
                ..Default::default()
            },
            message: String::from("miren https://spam.xyz/promo"),
            ..Default::default()
        };
        assert!(mod_engine.evaluate(&cfg, &link_ev).is_some());

        mod_engine.permit_user("viewer", 60);
        // Normal chat must NOT consume the user's !permit before they paste their link
        let normal_ev = KickEvent {
            kind: EventKind::Chat,
            user: ChatUser {
                username: String::from("viewer"),
                roles: vec![ChatRole::Everyone],
                ..Default::default()
            },
            message: String::from("hola.que tal [emote:123:KEKW] [emote:124:POG] [emote:125:GG] [emote:126:HYPE]"),
            ..Default::default()
        };
        assert!(mod_engine.evaluate(&cfg, &normal_ev).is_none());
        assert!(mod_engine.evaluate(&cfg, &link_ev).is_none());

        let allowed_clip = KickEvent {
            kind: EventKind::Chat,
            user: ChatUser {
                username: String::from("viewer"),
                roles: vec![ChatRole::Everyone],
                ..Default::default()
            },
            message: String::from("mira https://clips.kick.com/clip/123"),
            ..Default::default()
        };
        assert!(mod_engine.evaluate(&cfg, &allowed_clip).is_none());
    }
}
