use crate::config::{ChatCommand, ChatbotConfig};
use crate::events::{EventKind, KickEvent, KickStatusSnapshot};
use rand::Rng;
use std::collections::HashMap;
use std::time::{Duration, Instant};

#[derive(Debug, Clone)]
pub struct ChatbotContext {
    pub channel: String,
    pub viewers: u64,
    pub followers: u64,
    pub category: String,
    pub title: String,
    pub uptime: String,
    pub now_playing: String,
    pub queue_summary: String,
}

impl ChatbotContext {
    pub fn from_status(status: &KickStatusSnapshot, now_playing: &str, queue_summary: &str) -> Self {
        let uptime = match status.started_at {
            Some(start) if status.is_live => {
                let secs = (chrono::Utc::now() - start).num_seconds().max(0);
                let h = secs / 3600;
                let m = (secs % 3600) / 60;
                if h > 0 {
                    format!("{h}h {m}m")
                } else {
                    format!("{m}m")
                }
            }
            _ => String::from("offline"),
        };
        Self {
            channel: status.channel_slug.clone(),
            viewers: status.viewers,
            followers: status.followers,
            category: status.category.clone(),
            title: status.title.clone(),
            uptime,
            now_playing: now_playing.to_string(),
            queue_summary: queue_summary.to_string(),
        }
    }
}

pub enum CommandResult {
    NotACommand,
    Skipped { trigger: String, reason: &'static str },
    Reply { trigger: String, text: String },
    PermitUser { username: String, seconds: u64 },
}

pub struct Chatbot {
    global_cooldowns: HashMap<String, Instant>,
    user_cooldowns: HashMap<String, Instant>,
    timer_last_run: HashMap<String, Instant>,
    timer_chat_lines: HashMap<String, u32>,
}

impl Default for Chatbot {
    fn default() -> Self {
        Self::new()
    }
}

impl Chatbot {
    pub fn new() -> Self {
        Self {
            global_cooldowns: HashMap::new(),
            user_cooldowns: HashMap::new(),
            timer_last_run: HashMap::new(),
            timer_chat_lines: HashMap::new(),
        }
    }

    pub fn record_chat_line(&mut self, cfg: &ChatbotConfig) {
        for timer in &cfg.timers {
            if timer.enabled {
                *self.timer_chat_lines.entry(timer.id.clone()).or_insert(0) += 1;
            }
        }
    }

    pub fn handle_message(
        &mut self,
        cfg: &mut ChatbotConfig,
        event: &KickEvent,
        ctx: &ChatbotContext,
    ) -> CommandResult {
        if !cfg.enabled || event.kind != EventKind::Chat {
            return CommandResult::NotACommand;
        }
        let trimmed = event.message.trim();
        if !trimmed.starts_with('!') {
            return CommandResult::NotACommand;
        }
        let (trigger, args) = match trimmed.split_once(char::is_whitespace) {
            Some((head, rest)) => (head.to_lowercase(), rest.trim()),
            None => (trimmed.to_lowercase(), ""),
        };

        if trigger == "!permit" && event.user.has_at_least(crate::events::ChatRole::Moderator) {
            return match parse_permit_command(args) {
                Some((username, seconds)) => CommandResult::PermitUser { username, seconds },
                None => CommandResult::NotACommand,
            };
        }

        let now = Instant::now();
        let Some(cmd_idx) = cfg.commands.iter().position(|cmd| matches_command(cmd, &trigger))
        else {
            return CommandResult::NotACommand;
        };
        let command_trigger = cfg.commands[cmd_idx].trigger.clone();
        let cmd = &mut cfg.commands[cmd_idx];

        if !cmd.enabled {
            return CommandResult::Skipped {
                trigger: command_trigger,
                reason: "El comando está desactivado.",
            };
        }
        if !event.user.has_at_least(cmd.min_role) {
            return CommandResult::Skipped {
                trigger: command_trigger,
                reason: "El usuario no tiene el rol mínimo del comando.",
            };
        }
        if !event.test && self.is_on_cooldown(cmd, &event.user.username, now) {
            return CommandResult::Skipped {
                trigger: command_trigger,
                reason: "En espera por el cooldown del comando.",
            };
        }

        cmd.counter += 1;
        let reply = expand_variables(&cmd.response, &event.user.display_name, args, cmd.counter, ctx);
        if !event.test {
            self.mark_cooldown(cmd, &event.user.username, now);
        }
        CommandResult::Reply {
            trigger: command_trigger,
            text: reply,
        }
    }

    pub fn poll_due_timers(
        &mut self,
        cfg: &ChatbotConfig,
        ctx: &ChatbotContext,
    ) -> Vec<String> {
        if !cfg.enabled {
            return Vec::new();
        }
        let now = Instant::now();
        let mut messages = Vec::new();

        for timer in &cfg.timers {
            if !timer.enabled || timer.message.trim().is_empty() {
                continue;
            }
            let interval = Duration::from_secs(timer.interval_minutes.max(1) * 60);
            let lines = *self.timer_chat_lines.get(&timer.id).unwrap_or(&0);
            if lines < timer.min_chat_lines {
                continue;
            }
            let due = match self.timer_last_run.get(&timer.id) {
                Some(last) => now.duration_since(*last) >= interval,
                None => {
                    // Primer ciclo: arrancar el reloj, no mandar de inmediato.
                    self.timer_last_run.insert(timer.id.clone(), now);
                    false
                }
            };
            if due {
                self.timer_last_run.insert(timer.id.clone(), now);
                self.timer_chat_lines.insert(timer.id.clone(), 0);
                messages.push(expand_variables(&timer.message, &ctx.channel, "", 0, ctx));
            }
        }
        messages
    }

    fn is_on_cooldown(&self, cmd: &ChatCommand, username: &str, now: Instant) -> bool {
        if cmd.global_cooldown_secs > 0 {
            if let Some(last) = self.global_cooldowns.get(&cmd.id) {
                if now.duration_since(*last) < Duration::from_secs(cmd.global_cooldown_secs) {
                    return true;
                }
            }
        }
        if cmd.user_cooldown_secs > 0 {
            let key = format!("{}:{}", cmd.id, username.to_ascii_lowercase());
            if let Some(last) = self.user_cooldowns.get(&key) {
                if now.duration_since(*last) < Duration::from_secs(cmd.user_cooldown_secs) {
                    return true;
                }
            }
        }
        false
    }

    fn mark_cooldown(&mut self, cmd: &ChatCommand, username: &str, now: Instant) {
        self.global_cooldowns.insert(cmd.id.clone(), now);
        if cmd.user_cooldown_secs > 0 {
            if self.user_cooldowns.len() > 1000 {
                self.user_cooldowns
                    .retain(|_, ts| now.duration_since(*ts) <= Duration::from_secs(600));
            }
            let key = format!("{}:{}", cmd.id, username.to_ascii_lowercase());
            self.user_cooldowns.insert(key, now);
        }
    }
}

fn parse_permit_command(args: &str) -> Option<(String, u64)> {
    let mut parts = args.split_whitespace();
    let target = parts.next()?.trim_start_matches('@').to_string();
    if target.is_empty() {
        return None;
    }
    let secs = parts
        .next()
        .and_then(|s| s.parse::<u64>().ok())
        .unwrap_or(60)
        .clamp(10, 600);
    Some((target, secs))
}

pub fn matches_command(cmd: &ChatCommand, trigger_lower: &str) -> bool {
    cmd.trigger.trim().to_lowercase() == trigger_lower
        || cmd
            .aliases
            .iter()
            .any(|a| a.trim().to_lowercase() == trigger_lower)
}

pub fn expand_variables(
    template: &str,
    user: &str,
    args: &str,
    count: u64,
    ctx: &ChatbotContext,
) -> String {
    let touser = args
        .split_whitespace()
        .next()
        .map(|s| s.trim_start_matches('@'))
        .filter(|s| !s.is_empty())
        .unwrap_or(user);

    let mut out = template
        .replace("$(user)", user)
        .replace("$(touser)", touser)
        .replace("$(channel)", &ctx.channel)
        .replace("$(args)", args)
        .replace("$(count)", &count.to_string())
        .replace("$(uptime)", &ctx.uptime)
        .replace("$(viewers)", &ctx.viewers.to_string())
        .replace("$(followers)", &ctx.followers.to_string())
        .replace("$(game)", &ctx.category)
        .replace("$(title)", &ctx.title)
        .replace("$(song)", &ctx.now_playing)
        .replace("$(queue)", &ctx.queue_summary);

    while let Some(start) = out.find("$(random ") {
        let Some(end) = out[start..].find(')') else {
            break;
        };
        let inner = &out[start + 9..start + end];
        let val = parse_random_range(inner);
        out.replace_range(start..=start + end, &val.to_string());
    }
    out
}

fn parse_random_range(expr: &str) -> i64 {
    let Some((a, b)) = expr.trim().split_once('-') else {
        return rand::thread_rng().gen_range(1..=100);
    };
    let min: i64 = a.trim().parse().unwrap_or(1);
    let max: i64 = b.trim().parse().unwrap_or(100);
    let (lo, hi) = if min <= max { (min, max) } else { (max, min) };
    rand::thread_rng().gen_range(lo..=hi)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::events::{ChatRole, ChatUser};

    #[test]
    fn chatbot_expands_variables_and_increments_counter() {
        let mut bot = Chatbot::new();
        let mut cfg = ChatbotConfig {
            enabled: true,
            commands: vec![ChatCommand {
                trigger: String::from("!beso"),
                aliases: vec![String::from("!abrazo")],
                response: String::from("$(user) abrazó a $(touser) (#$(count))"),
                min_role: ChatRole::Everyone,
                ..Default::default()
            }],
            timers: vec![],
        };
        let event = KickEvent {
            kind: EventKind::Chat,
            user: ChatUser {
                username: String::from("alvaro"),
                display_name: String::from("Alvaro"),
                ..Default::default()
            },
            message: String::from("!abrazo @Santi"),
            ..Default::default()
        };
        let ctx = ChatbotContext {
            channel: String::from("kickflip"),
            viewers: 50,
            followers: 200,
            category: String::from("Skate"),
            title: String::from("Stream"),
            uptime: String::from("1h 10m"),
            now_playing: String::from("Goldfinger - Superman"),
            queue_summary: String::from("2 canciones"),
        };

        let CommandResult::Reply { text: reply, .. } = bot.handle_message(&mut cfg, &event, &ctx)
        else {
            panic!("expected reply");
        };
        assert_eq!(reply, "Alvaro abrazó a Santi (#1)");
        assert_eq!(cfg.commands[0].counter, 1);
    }

    #[test]
    fn skipped_commands_report_a_reason() {
        let mut bot = Chatbot::new();
        let mut cfg = ChatbotConfig {
            enabled: true,
            commands: vec![ChatCommand {
                trigger: String::from("!hola"),
                enabled: false,
                min_role: ChatRole::Moderator,
                ..Default::default()
            }],
            timers: vec![],
        };
        let event = KickEvent {
            kind: EventKind::Chat,
            user: ChatUser {
                username: String::from("viewer"),
                display_name: String::from("Viewer"),
                ..Default::default()
            },
            message: String::from("!hola"),
            ..Default::default()
        };
        let ctx = ChatbotContext {
            channel: String::from("kickflip"),
            viewers: 0,
            followers: 0,
            category: String::new(),
            title: String::new(),
            uptime: String::from("offline"),
            now_playing: String::new(),
            queue_summary: String::new(),
        };

        let CommandResult::Skipped { reason, .. } = bot.handle_message(&mut cfg, &event, &ctx)
        else {
            panic!("expected skipped");
        };
        assert!(reason.contains("desactivado"));

        cfg.commands[0].enabled = true;
        let CommandResult::Skipped { reason, .. } = bot.handle_message(&mut cfg, &event, &ctx)
        else {
            panic!("expected role skip");
        };
        assert!(reason.contains("rol"));
    }
}
