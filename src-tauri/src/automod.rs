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
        }
    }

    pub fn permit_user(&mut self, username: &str, seconds: u64) {
        let key = username.trim().trim_start_matches('@').to_ascii_lowercase();
        if !key.is_empty() {
            self.permits
                .insert(key, Instant::now() + Duration::from_secs(seconds.clamp(10, 600)));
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
            if let Some(word) = matches_banned_word(msg, &cfg.banned_words) {
                return Some(self.record(event, &cfg.banned_words_rule, format!("Palabra prohibida: {word}")));
            }
        }

        if cfg.anti_links_rule.enabled
            && !self.consume_if_permitted(&event.user.username)
            && has_blocked_link(msg, &cfg.allowed_domains)
        {
            return Some(self.record(event, &cfg.anti_links_rule, String::from("Enlace no permitido")));
        }

        if cfg.anti_caps_rule.enabled && is_excessive_caps(msg, cfg.caps_min_length, cfg.caps_max_percent) {
            return Some(self.record(event, &cfg.anti_caps_rule, String::from("Exceso de mayúsculas")));
        }

        if cfg.anti_spam_rule.enabled
            && (has_excessive_repeats_or_symbols(msg, cfg.max_repeated_chars, cfg.max_symbols)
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
        let norm = msg.to_ascii_lowercase();
        let now = Instant::now();
        let entry = self.recent_msgs.entry(key).or_insert((norm.clone(), 0, now));
        if entry.0 == norm && now.duration_since(entry.2) <= Duration::from_secs(20) {
            entry.1 += 1;
            entry.2 = now;
            return entry.1 >= 3;
        }
        *entry = (norm, 1, now);
        false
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

fn matches_banned_word(msg: &str, words: &[String]) -> Option<String> {
    let lower = msg.to_ascii_lowercase();
    for raw in words {
        let term = raw.trim();
        if term.is_empty() {
            continue;
        }
        if let Some(pattern) = term.strip_prefix("regex:") {
            if let Ok(re) = Regex::new(pattern) {
                if re.is_match(msg) {
                    return Some(term.to_string());
                }
            }
        } else if lower.contains(&term.to_ascii_lowercase()) {
            return Some(term.to_string());
        }
    }
    None
}

fn has_blocked_link(msg: &str, allowed_domains: &[String]) -> bool {
    static DOMAIN_RE: OnceLock<Regex> = OnceLock::new();
    let re = DOMAIN_RE.get_or_init(|| {
        Regex::new(r"(?i)(?:https?://)?(?:www\.)?([a-z0-9-]+\.[a-z]{2,})(?:/\S*)?").expect("domain regex")
    });
    for caps in re.captures_iter(msg) {
        let Some(domain) = caps.get(1).map(|m| m.as_str().to_ascii_lowercase()) else {
            continue;
        };
        let is_allowed = allowed_domains.iter().any(|allowed| {
            let clean = allowed.trim().to_ascii_lowercase();
            !clean.is_empty() && (domain == clean || domain.ends_with(&format!(".{clean}")))
        });
        if !is_allowed {
            return true;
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
        assert!(mod_engine.evaluate(&cfg, &link_ev).is_none());
    }
}
