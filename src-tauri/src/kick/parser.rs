use crate::events::{ChatRole, ChatUser, EventKind, KickEvent};
use chrono::{DateTime, Utc};
use serde_json::Value;
use sha2::{Digest, Sha256};

#[derive(Debug, Clone)]
pub struct PusherEnvelope {
    pub event: String,
    pub data: Value,
}

pub fn parse_pusher_frame(raw: &str) -> Option<PusherEnvelope> {
    let root: Value = serde_json::from_str(raw).ok()?;
    let event = root.get("event")?.as_str()?.to_string();
    let data = match root.get("data") {
        Some(Value::String(inner)) => serde_json::from_str(inner).unwrap_or(Value::String(inner.clone())),
        Some(other) => other.clone(),
        None => Value::Null,
    };
    Some(PusherEnvelope { event, data })
}

pub fn parse_kick_event(event_name: &str, data: &Value) -> Option<KickEvent> {
    let normalized = normalize_event_name(event_name);
    match normalized.as_str() {
        "chatmessageevent" => parse_chat_message(data),
        "subscriptionevent" | "channelsubscriptionevent" => parse_subscription(data),
        "giftedsubscriptionsevent" => parse_gifted_subs(data),
        "followersupdated" | "followevent" => parse_followers_updated(data),
        "streamhostevent" => parse_stream_host(data),
        "rewardredeemedevent" => parse_reward_redeemed(data),
        "kicksgifted" | "kicks.gifted" | "kicksgiftedevent" => parse_kicks_gifted(data),
        "messagedeletedevent" => parse_message_deleted(data),
        "userbannedevent" => parse_user_banned(data),
        _ => None,
    }
}

fn normalize_event_name(name: &str) -> String {
    name.rsplit('\\').next().unwrap_or(name).to_ascii_lowercase()
}

fn parse_chat_message(data: &Value) -> Option<KickEvent> {
    let id = str_field(data, &["id"]).unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
    let content = str_field(data, &["content", "message"]).unwrap_or_default();
    let sender = data.get("sender")?;
    let user = parse_user(sender);
    let timestamp = data
        .get("created_at")
        .and_then(|v| v.as_str())
        .and_then(parse_iso_timestamp)
        .unwrap_or_else(Utc::now);

    Some(KickEvent {
        id,
        kind: EventKind::Chat,
        timestamp,
        user,
        message: content,
        ..Default::default()
    })
}

fn deterministic_event_id(kind_tag: &str, data: &Value, parts: &[&str]) -> String {
    if let Some(explicit) = str_field(data, &["id", "uuid", "event_id"]) {
        return format!("{kind_tag}:{explicit}");
    }
    let ts = str_field(data, &["created_at", "timestamp", "gifted_at"])
        .unwrap_or_else(|| format!("t{}", Utc::now().timestamp() / 5));
    let mut hasher = Sha256::new();
    hasher.update(kind_tag.as_bytes());
    hasher.update(b"|");
    hasher.update(ts.as_bytes());
    for part in parts {
        hasher.update(b"|");
        hasher.update(part.as_bytes());
    }
    let hex_digest = hex::encode(hasher.finalize());
    format!("{kind_tag}:{}", &hex_digest[..16])
}

fn parse_subscription(data: &Value) -> Option<KickEvent> {
    let username = str_field(data, &["username"])
        .or_else(|| nested_str(data, "user", "username"))
        .unwrap_or_else(|| String::from("alguien"));
    let months = data.get("months").and_then(Value::as_u64).unwrap_or(1) as u32;
    let id = deterministic_event_id("sub", data, &[&username, &months.to_string()]);

    Some(KickEvent {
        id,
        kind: EventKind::Sub,
        user: ChatUser {
            username: username.clone(),
            display_name: username,
            ..Default::default()
        },
        months: months.max(1),
        amount: months.max(1) as u64,
        ..Default::default()
    })
}

fn parse_gifted_subs(data: &Value) -> Option<KickEvent> {
    let gifter = str_field(data, &["gifter_username", "username"])
        .or_else(|| nested_str(data, "gifter", "username"))
        .unwrap_or_else(|| String::from("anónimo"));
    let recipients: Vec<String> = data
        .get("gifted_usernames")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(Value::as_str)
                .map(ToString::to_string)
                .collect()
        })
        .unwrap_or_default();
    let count = if !recipients.is_empty() {
        recipients.len() as u64
    } else {
        data.get("quantity")
            .or_else(|| data.get("gifted_count"))
            .and_then(Value::as_u64)
            .unwrap_or(1)
    };
    let id = deterministic_event_id("giftsub", data, &[&gifter, &count.to_string()]);

    Some(KickEvent {
        id,
        kind: EventKind::GiftSub,
        user: ChatUser {
            username: gifter.clone(),
            display_name: gifter,
            ..Default::default()
        },
        amount: count.max(1),
        recipients,
        ..Default::default()
    })
}

fn parse_followers_updated(data: &Value) -> Option<KickEvent> {
    if data.get("followed").and_then(Value::as_bool) == Some(false) {
        return None;
    }
    let username = str_field(data, &["username"])
        .or_else(|| nested_str(data, "follower", "username"))
        .map(|name| name.trim().to_string())
        .filter(|name| !name.is_empty());
    let followers = data
        .get("followersCount")
        .or_else(|| data.get("followers_count"))
        .and_then(|value| {
            value
                .as_u64()
                .or_else(|| value.as_str().and_then(|raw| raw.trim().parse::<u64>().ok()))
        })
        .unwrap_or(0);
    // Kick manda el contador sin nombre en el feed público. Si tampoco hay
    // contador ni nombre, no hay forma de saber que pasó.
    if username.is_none() && followers == 0 {
        return None;
    }
    let display_name = username
        .clone()
        .unwrap_or_else(|| String::from("Nuevo seguidor"));
    let id = deterministic_event_id("follow", data, &[&display_name, &followers.to_string()]);

    Some(KickEvent {
        id,
        kind: EventKind::Follow,
        user: ChatUser {
            username: username.unwrap_or_default(),
            display_name,
            ..Default::default()
        },
        amount: followers,
        ..Default::default()
    })
}

fn parse_stream_host(data: &Value) -> Option<KickEvent> {
    let host = str_field(data, &["host_username", "username"])
        .or_else(|| nested_str(data, "host", "username"))
        .unwrap_or_else(|| String::from("alguien"));
    let viewers = data
        .get("number_viewers")
        .or_else(|| data.get("viewers_count"))
        .and_then(Value::as_u64)
        .unwrap_or(0);
    let id = deterministic_event_id("raid", data, &[&host, &viewers.to_string()]);

    Some(KickEvent {
        id,
        kind: EventKind::Raid,
        user: ChatUser {
            username: host.clone(),
            display_name: host,
            ..Default::default()
        },
        amount: viewers,
        viewers,
        ..Default::default()
    })
}

fn parse_reward_redeemed(data: &Value) -> Option<KickEvent> {
    let username = str_field(data, &["username"])
        .or_else(|| nested_str(data, "redeemer", "username"))
        .or_else(|| nested_str(data, "user", "username"))
        .unwrap_or_else(|| String::from("alguien"));
    let reward_id = str_field(data, &["reward_id"])
        .or_else(|| nested_str(data, "reward", "id"))
        .unwrap_or_default();
    let reward_title = str_field(data, &["reward_title"])
        .or_else(|| nested_str(data, "reward", "title"))
        .unwrap_or_else(|| String::from("Recompensa"));
    let cost = data
        .get("reward_cost")
        .or_else(|| data.get("reward").and_then(|r| r.get("cost")))
        .and_then(Value::as_u64)
        .unwrap_or(0);
    let user_input = str_field(data, &["user_input", "message"]).unwrap_or_default();
    let id = deterministic_event_id("reward", data, &[&username, &reward_id, &user_input]);

    Some(KickEvent {
        id,
        kind: EventKind::Reward,
        user: ChatUser {
            username: username.clone(),
            display_name: username,
            ..Default::default()
        },
        reward_id,
        reward_title,
        amount: cost,
        message: user_input,
        ..Default::default()
    })
}

fn parse_kicks_gifted(data: &Value) -> Option<KickEvent> {
    let username = nested_str(data, "sender", "username")
        .or_else(|| str_field(data, &["username", "sender_username"]))
        .unwrap_or_else(|| String::from("alguien"));
    let amount = data
        .get("gift")
        .and_then(|g| g.get("amount"))
        .or_else(|| data.get("amount"))
        .and_then(Value::as_u64)
        .unwrap_or(0);
    let gift_name = data
        .get("gift")
        .and_then(|g| g.get("name"))
        .and_then(Value::as_str)
        .map(ToString::to_string)
        .unwrap_or_else(|| String::from("Kicks"));
    let message = str_field(data, &["message"]).unwrap_or_default();
    let id = deterministic_event_id("kicks", data, &[&username, &amount.to_string(), &message]);

    Some(KickEvent {
        id,
        kind: EventKind::Kicks,
        user: ChatUser {
            username: username.clone(),
            display_name: username,
            ..Default::default()
        },
        amount,
        gift_name,
        message,
        ..Default::default()
    })
}

fn parse_message_deleted(data: &Value) -> Option<KickEvent> {
    let target_id = nested_str(data, "message", "id")
        .or_else(|| str_field(data, &["id", "message_id"]))?;
    Some(KickEvent {
        kind: EventKind::MessageDeleted,
        target_id,
        ..Default::default()
    })
}

fn parse_user_banned(data: &Value) -> Option<KickEvent> {
    let username = nested_str(data, "user", "username")
        .or_else(|| str_field(data, &["username"]))
        .unwrap_or_default();
    let expires_at = data
        .get("expires_at")
        .and_then(Value::as_str)
        .and_then(parse_iso_timestamp);
    let duration_secs = data
        .get("duration")
        .and_then(Value::as_u64)
        .map(|mins| mins.saturating_mul(60))
        .unwrap_or_else(|| {
            expires_at
                .map(|until| (until - Utc::now()).num_seconds().max(0) as u64)
                .unwrap_or(0)
        });
    let permanent = data
        .get("permanent")
        .and_then(Value::as_bool)
        .unwrap_or_else(|| expires_at.is_none() && duration_secs == 0);
    Some(KickEvent {
        kind: EventKind::ModAction,
        user: ChatUser {
            username: username.clone(),
            display_name: username,
            ..Default::default()
        },
        mod_action: if permanent {
            String::from("ban")
        } else {
            String::from("timeout")
        },
        duration_secs,
        ..Default::default()
    })
}

fn parse_user(sender: &Value) -> ChatUser {
    let id = sender
        .get("id")
        .and_then(|v| v.as_u64().map(|n| n.to_string()).or_else(|| v.as_str().map(ToString::to_string)))
        .unwrap_or_default();
    let username = str_field(sender, &["username", "slug"]).unwrap_or_default();
    let identity = sender.get("identity").unwrap_or(&Value::Null);
    let color = str_field(identity, &["color"]).unwrap_or_else(|| String::from("#53FC18"));

    let mut roles = vec![ChatRole::Everyone];
    let mut badges = Vec::new();
    for badge in identity.get("badges").and_then(Value::as_array).into_iter().flatten() {
        let b_type = badge
            .get("type")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_ascii_lowercase();
        if !b_type.is_empty() {
            badges.push(b_type.clone());
        }
        match b_type.as_str() {
            "broadcaster" => roles.push(ChatRole::Broadcaster),
            "moderator" => roles.push(ChatRole::Moderator),
            "vip" => roles.push(ChatRole::Vip),
            "subscriber" | "sub_gifter" => roles.push(ChatRole::Subscriber),
            "founder" => roles.push(ChatRole::Founder),
            "og" => roles.push(ChatRole::Og),
            "follower" => roles.push(ChatRole::Follower),
            _ => {}
        }
    }
    for (key, role) in [
        ("is_broadcaster", ChatRole::Broadcaster),
        ("is_channel_owner", ChatRole::Broadcaster),
        ("is_moderator", ChatRole::Moderator),
        ("is_vip", ChatRole::Vip),
        ("is_subscribed", ChatRole::Subscriber),
    ] {
        if sender.get(key).and_then(Value::as_bool) == Some(true) && !roles.contains(&role) {
            roles.push(role);
        }
    }

    ChatUser {
        id,
        display_name: username.clone(),
        username,
        color,
        avatar_url: String::new(),
        roles,
        badges,
    }
}

fn str_field(obj: &Value, keys: &[&str]) -> Option<String> {
    for key in keys {
        if let Some(val) = obj.get(*key) {
            if let Some(s) = val.as_str() {
                return Some(s.to_string());
            }
            if let Some(n) = val.as_u64() {
                return Some(n.to_string());
            }
        }
    }
    None
}

fn nested_str(obj: &Value, parent: &str, key: &str) -> Option<String> {
    obj.get(parent).and_then(|p| str_field(p, &[key]))
}

fn parse_iso_timestamp(raw: &str) -> Option<DateTime<Utc>> {
    DateTime::parse_from_rfc3339(raw)
        .ok()
        .map(|dt| dt.with_timezone(&Utc))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_chat_message_with_badges_and_emotes() {
        let frame = r##"{"event":"App\\Events\\ChatMessageEvent","channel":"chatrooms.123.v2","data":"{\"id\":\"m1\",\"content\":\"hola [emote:123:Pog]\",\"sender\":{\"id\":42,\"username\":\"skater99\",\"identity\":{\"color\":\"#00E5FF\",\"badges\":[{\"type\":\"moderator\"},{\"type\":\"subscriber\"}]}}}"}"##;

        let env = parse_pusher_frame(frame).expect("envelope");
        let ev = parse_kick_event(&env.event, &env.data).expect("event");

        assert_eq!(ev.kind, EventKind::Chat);
        assert_eq!(ev.id, "m1");
        assert_eq!(ev.user.username, "skater99");
        assert_eq!(ev.message, "hola [emote:123:Pog]");
        assert!(ev.user.has_at_least(ChatRole::Moderator));
    }

    #[test]
    fn follow_event_and_followers_updated_both_parse() {
        // Kick emite los dos nombres según el canal/región: FollowEvent trae el
        // nombre del seguidor; FollowersUpdated solo el contador.
        let named = serde_json::json!({
            "follower": { "username": "nuevo", "user_id": 42 }
        });
        let ev = parse_kick_event("App\\Events\\FollowEvent", &named).expect("follow");
        assert_eq!(ev.kind, EventKind::Follow);
        assert_eq!(ev.user.username, "nuevo");

        let counted = serde_json::json!({ "followed": true, "followersCount": 4321 });
        let ev = parse_kick_event("App\\Events\\FollowersUpdated", &counted).expect("counted");
        assert_eq!(ev.kind, EventKind::Follow);
        assert_eq!(ev.amount, 4321);
    }

    #[test]
    fn parses_kicks_gifted_and_reward_redeemed() {
        let kicks_data = serde_json::json!({
            "sender": { "username": "fan1" },
            "gift": { "amount": 500, "name": "Gold Kick" },
            "message": "grande pa"
        });
        let kicks_ev = parse_kick_event("KicksGifted", &kicks_data).expect("kicks");
        assert_eq!(kicks_ev.kind, EventKind::Kicks);
        assert_eq!(kicks_ev.amount, 500);
        assert_eq!(kicks_ev.gift_name, "Gold Kick");

        let reward_data = serde_json::json!({
            "username": "viewer2",
            "reward_title": "Leer TTS",
            "reward_cost": 250,
            "user_input": "saluden al chat"
        });
        let reward_ev = parse_kick_event("RewardRedeemedEvent", &reward_data).expect("reward");
        assert_eq!(reward_ev.kind, EventKind::Reward);
        assert_eq!(reward_ev.reward_title, "Leer TTS");
        assert_eq!(reward_ev.amount, 250);
    }

    #[test]
    fn accepts_count_only_follow_events() {
        let data = serde_json::json!({ "followersCount": 123 });
        let event = parse_kick_event("App\\Events\\FollowersUpdated", &data).expect("follow");
        assert_eq!(event.kind, EventKind::Follow);
        assert_eq!(event.amount, 123);
        assert_eq!(event.user.username, "");
        assert_eq!(event.user.display_name, "Nuevo seguidor");
    }

    #[test]
    fn parses_event_suffix_aliases() {
        let kicks = parse_kick_event(
            "App\\Events\\KicksGiftedEvent",
            &serde_json::json!({
                "sender": { "username": "fan1" },
                "gift": { "amount": 50, "name": "Kick" }
            }),
        )
        .expect("kicks");
        assert_eq!(kicks.kind, EventKind::Kicks);

        let sub = parse_kick_event(
            "App\\Events\\ChannelSubscriptionEvent",
            &serde_json::json!({ "username": "sub1", "months": 2 }),
        )
        .expect("sub");
        assert_eq!(sub.kind, EventKind::Sub);
        assert_eq!(sub.months, 2);
    }

    #[test]
    fn timeout_with_expires_at_is_not_a_permanent_ban() {
        let expires = (Utc::now() + chrono::Duration::minutes(5)).to_rfc3339();
        let data = serde_json::json!({
            "user": { "username": "troll" },
            "expires_at": expires
        });
        let event = parse_kick_event("UserBannedEvent", &data).expect("ban");
        assert_eq!(event.mod_action, "timeout");
        assert!(event.duration_secs > 0);
    }
}
