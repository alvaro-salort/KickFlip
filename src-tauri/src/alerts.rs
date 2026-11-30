use crate::config::{AlertAnimation, AlertRule};
use crate::events::{EventKind, KickEvent};
use serde::Serialize;
use std::collections::{HashMap, VecDeque};
use std::time::{Duration, Instant};

const MAX_COOLDOWN_ENTRIES: usize = 2000;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TriggeredAlert {
    pub id: String,
    pub rule_id: String,
    pub event_kind: EventKind,
    pub title: String,
    pub subtitle: String,
    pub username: String,
    pub amount: u64,
    pub sound_url: String,
    pub sound_builtin: String,
    pub media_url: String,
    pub media_is_video: bool,
    pub volume: f32,
    pub duration_ms: u64,
    pub animation: AlertAnimation,
    pub accent_color: String,
    pub tts_text: Option<String>,
    pub test: bool,
}

pub struct AlertMatcher {
    cooldowns: HashMap<String, Instant>,
    order: VecDeque<String>,
}

impl Default for AlertMatcher {
    fn default() -> Self {
        Self::new()
    }
}

impl AlertMatcher {
    pub fn new() -> Self {
        Self {
            cooldowns: HashMap::new(),
            order: VecDeque::new(),
        }
    }

    pub fn match_and_build(
        &mut self,
        rules: &[AlertRule],
        event: &KickEvent,
        overlay_port: u16,
        overlay_token: &str,
    ) -> Option<TriggeredAlert> {
        let now = Instant::now();
        let rule = select_rule(rules, event, &self.cooldowns, now)?;
        if !event.test {
            self.mark_played(rule, event, now);
        }
        Some(build_triggered_alert(rule, event, overlay_port, overlay_token))
    }

    fn mark_played(&mut self, rule: &AlertRule, event: &KickEvent, now: Instant) {
        let key = cooldown_key(rule, event);
        if !self.cooldowns.contains_key(&key) {
            while self.order.len() >= MAX_COOLDOWN_ENTRIES {
                if let Some(oldest) = self.order.pop_front() {
                    self.cooldowns.remove(&oldest);
                }
            }
            self.order.push_back(key.clone());
        }
        self.cooldowns.insert(key, now);
    }
}

fn cooldown_key(rule: &AlertRule, event: &KickEvent) -> String {
    let who = event.user.username.trim();
    let who = if who.is_empty() || who.eq_ignore_ascii_case("nuevo seguidor") {
        event.id.as_str()
    } else {
        who
    };
    format!("{}:{}", rule.id, who)
}

fn select_rule<'a>(
    rules: &'a [AlertRule],
    event: &KickEvent,
    cooldowns: &HashMap<String, Instant>,
    now: Instant,
) -> Option<&'a AlertRule> {
    rules
        .iter()
        .filter(|rule| is_eligible(rule, event, cooldowns, now))
        .max_by(|left, right| {
            specificity(left)
                .cmp(&specificity(right))
                .then_with(|| right.order.cmp(&left.order))
        })
}

fn is_eligible(
    rule: &AlertRule,
    event: &KickEvent,
    cooldowns: &HashMap<String, Instant>,
    now: Instant,
) -> bool {
    if !rule.enabled || rule.event_kind != event.kind {
        return false;
    }
    if matches!(event.kind, EventKind::Kicks | EventKind::GiftSub | EventKind::Raid)
        && event.amount < rule.min_amount
    {
        return false;
    }
    if event.kind == EventKind::Reward
        && !reward_matches(&rule.reward_match, &event.reward_title, &event.reward_id)
    {
        return false;
    }
    if event.test || rule.cooldown_seconds == 0 {
        return true;
    }
    let key = cooldown_key(rule, event);
    match cooldowns.get(&key) {
        Some(last) => now.duration_since(*last) >= Duration::from_secs(rule.cooldown_seconds),
        None => true,
    }
}

fn specificity(rule: &AlertRule) -> u64 {
    let reward_bonus: u64 = if rule.event_kind == EventKind::Reward {
        let pattern = rule.reward_match.trim();
        if pattern.is_empty() || pattern == "*" {
            1_000_000
        } else if !pattern.contains('*') {
            3_000_000
        } else {
            2_000_000
        }
    } else {
        0
    };
    reward_bonus.saturating_add(rule.min_amount.saturating_mul(100))
}

pub fn reward_matches(pattern: &str, title: &str, reward_id: &str) -> bool {
    let clean = pattern.trim().to_lowercase();
    if clean.is_empty() || clean == "*" {
        return true;
    }
    let title_low = title.trim().to_lowercase();
    let id_low = reward_id.trim().to_lowercase();
    if !clean.contains('*') {
        return clean == title_low || (!id_low.is_empty() && clean == id_low);
    }
    wildcard_match(&clean, &title_low)
}

fn wildcard_match(pattern: &str, text: &str) -> bool {
    let parts: Vec<&str> = pattern.split('*').collect();
    if parts.len() == 1 {
        return pattern == text;
    }
    let mut remainder = text;
    for (idx, part) in parts.iter().enumerate() {
        if part.is_empty() {
            continue;
        }
        if idx == 0 {
            if let Some(rest) = remainder.strip_prefix(part) {
                remainder = rest;
            } else {
                return false;
            }
        } else if idx == parts.len() - 1 {
            return remainder.ends_with(part);
        } else if let Some(pos) = remainder.find(part) {
            remainder = &remainder[pos + part.len()..];
        } else {
            return false;
        }
    }
    true
}

fn render_template(template: &str, event: &KickEvent) -> String {
    let user = if event.user.display_name.is_empty() {
        &event.user.username
    } else {
        &event.user.display_name
    };
    template
        .replace("{user}", user)
        .replace("{amount}", &event.amount.to_string())
        .replace("{months}", &event.months.max(1).to_string())
        .replace("{reward}", &event.reward_title)
        .replace("{message}", &event.message)
}

fn build_triggered_alert(
    rule: &AlertRule,
    event: &KickEvent,
    overlay_port: u16,
    overlay_token: &str,
) -> TriggeredAlert {
    let (sound_builtin, sound_url) = if let Some(builtin) = rule.sound_id.strip_prefix("builtin:") {
        (builtin.to_string(), String::new())
    } else if !rule.sound_id.is_empty() {
        (
            String::new(),
            format!(
                "http://127.0.0.1:{}/sounds/{}?token={}",
                overlay_port, rule.sound_id, overlay_token
            ),
        )
    } else {
        (String::new(), String::new())
    };

    let media_file = rule.media_file.trim();
    let media_url = if media_file.is_empty() {
        String::new()
    } else if media_file.starts_with("http://") || media_file.starts_with("https://") {
        media_file.to_string()
    } else {
        format!(
            "http://127.0.0.1:{}/media/{}?token={}",
            overlay_port, media_file, overlay_token
        )
    };
    let media_lower = media_file
        .to_ascii_lowercase()
        .split('?')
        .next()
        .unwrap_or("")
        .to_string();
    let media_is_video = media_lower.ends_with(".webm") || media_lower.ends_with(".mp4");

    let title = render_template(&rule.title_template, event);
    let subtitle = render_template(&rule.subtitle_template, event);
    let tts_text = if rule.speak_tts {
        let spoken = if event.message.trim().is_empty() {
            title.clone()
        } else {
            format!("{title}. {}", event.message.trim())
        };
        Some(spoken)
    } else {
        None
    };

    TriggeredAlert {
        id: uuid::Uuid::new_v4().to_string(),
        rule_id: rule.id.clone(),
        event_kind: event.kind,
        title,
        subtitle,
        username: event.user.username.clone(),
        amount: event.amount,
        sound_url,
        sound_builtin,
        media_url,
        media_is_video,
        volume: rule.volume.clamp(0.0, 1.0),
        duration_ms: rule.duration_ms.clamp(1000, 30000),
        animation: rule.animation,
        accent_color: rule.accent_color.clone(),
        tts_text,
        test: event.test,
    }
}

pub fn synthetic_test_event(rule: &AlertRule) -> KickEvent {
    use crate::events::ChatUser;
    let amount = rule.min_amount.max(match rule.event_kind {
        EventKind::Kicks => 250,
        EventKind::GiftSub => 5,
        EventKind::Raid => 42,
        _ => 1,
    });
    let reward_title = if rule.reward_match.is_empty() || rule.reward_match == "*" {
        String::from("Saludar en vivo")
    } else {
        rule.reward_match.replace('*', "VIP")
    };
    KickEvent {
        kind: rule.event_kind,
        user: ChatUser {
            username: String::from("SkaterPro"),
            display_name: String::from("SkaterPro"),
            ..Default::default()
        },
        amount,
        months: 3,
        reward_title,
        message: String::from("¡Buen kickflip en vivo!"),
        test: true,
        ..Default::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::events::ChatUser;

    #[test]
    fn higher_threshold_rule_wins_over_generic_rule() {
        let rules = vec![
            AlertRule {
                id: String::from("generic"),
                event_kind: EventKind::Kicks,
                min_amount: 1,
                title_template: String::from("low {amount}"),
                ..Default::default()
            },
            AlertRule {
                id: String::from("vip"),
                event_kind: EventKind::Kicks,
                min_amount: 500,
                title_template: String::from("high {amount}"),
                ..Default::default()
            },
        ];

        let event = KickEvent {
            kind: EventKind::Kicks,
            amount: 1000,
            user: ChatUser {
                username: String::from("juan"),
                display_name: String::from("Juan"),
                ..Default::default()
            },
            ..Default::default()
        };

        let mut matcher = AlertMatcher::new();
        let alert = matcher.match_and_build(&rules, &event, 3877, "tok").expect("matched");
        assert_eq!(alert.rule_id, "vip");
        assert_eq!(alert.title, "high 1000");
    }

    #[test]
    fn cooldown_blocks_rapid_repeat_for_same_user() {
        let rules = vec![AlertRule {
            id: String::from("follow"),
            event_kind: EventKind::Follow,
            cooldown_seconds: 60,
            ..Default::default()
        }];
        let event = KickEvent {
            kind: EventKind::Follow,
            user: ChatUser {
                username: String::from("ana"),
                ..Default::default()
            },
            ..Default::default()
        };

        let mut matcher = AlertMatcher::new();
        assert!(matcher.match_and_build(&rules, &event, 3877, "t").is_some());
        assert!(matcher.match_and_build(&rules, &event, 3877, "t").is_none());
    }

    #[test]
    fn external_media_urls_are_not_rewritten_to_local_server() {
        let rule = AlertRule {
            id: String::from("follow"),
            event_kind: EventKind::Follow,
            media_file: String::from("https://media.tenor.com/abc/kickflip.gif"),
            ..Default::default()
        };
        let event = KickEvent {
            kind: EventKind::Follow,
            ..Default::default()
        };
        let alert = build_triggered_alert(&rule, &event, 3877, "tok");
        assert_eq!(
            alert.media_url,
            "https://media.tenor.com/abc/kickflip.gif"
        );
        assert!(!alert.media_is_video);
    }

    #[test]
    fn unnamed_followers_do_not_share_cooldown_key() {
        let rules = vec![AlertRule {
            id: String::from("follow"),
            event_kind: EventKind::Follow,
            cooldown_seconds: 60,
            ..Default::default()
        }];
        let first = KickEvent {
            id: String::from("follow-1"),
            kind: EventKind::Follow,
            user: ChatUser {
                display_name: String::from("Nuevo seguidor"),
                ..Default::default()
            },
            ..Default::default()
        };
        let second = KickEvent {
            id: String::from("follow-2"),
            kind: EventKind::Follow,
            user: ChatUser {
                display_name: String::from("Nuevo seguidor"),
                ..Default::default()
            },
            ..Default::default()
        };
        let mut matcher = AlertMatcher::new();
        assert!(matcher.match_and_build(&rules, &first, 3877, "t").is_some());
        assert!(matcher.match_and_build(&rules, &second, 3877, "t").is_some());
    }
}
