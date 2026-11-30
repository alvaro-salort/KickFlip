use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum EventKind {
    Chat,
    Follow,
    Sub,
    GiftSub,
    Kicks,
    Raid,
    Reward,
    Poll,
    MessageDeleted,
    ModAction,
    StreamStatus,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ChatRole {
    Everyone,
    Follower,
    Subscriber,
    Founder,
    Og,
    Vip,
    Moderator,
    Broadcaster,
}

impl ChatRole {
    pub fn rank(self) -> u8 {
        match self {
            Self::Everyone => 0,
            Self::Follower => 1,
            Self::Subscriber => 2,
            Self::Founder => 3,
            Self::Og => 4,
            Self::Vip => 5,
            Self::Moderator => 6,
            Self::Broadcaster => 7,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct ChatUser {
    pub id: String,
    pub username: String,
    pub display_name: String,
    pub color: String,
    pub avatar_url: String,
    pub roles: Vec<ChatRole>,
    pub badges: Vec<String>,
}

impl ChatUser {
    pub fn highest_role(&self) -> ChatRole {
        self.roles
            .iter()
            .copied()
            .max_by_key(|role| role.rank())
            .unwrap_or(ChatRole::Everyone)
    }

    pub fn has_at_least(&self, min_role: ChatRole) -> bool {
        self.highest_role().rank() >= min_role.rank()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct KickEvent {
    pub id: String,
    pub kind: EventKind,
    pub timestamp: DateTime<Utc>,
    pub user: ChatUser,
    pub message: String,
    pub amount: u64,
    pub months: u32,
    pub gift_name: String,
    pub reward_id: String,
    pub reward_title: String,
    pub recipients: Vec<String>,
    pub viewers: u64,
    pub is_live: bool,
    pub category: String,
    pub target_id: String,
    pub mod_action: String,
    pub duration_secs: u64,
    pub test: bool,
}

impl Default for KickEvent {
    fn default() -> Self {
        Self {
            id: Uuid::new_v4().to_string(),
            kind: EventKind::Chat,
            timestamp: Utc::now(),
            user: ChatUser::default(),
            message: String::new(),
            amount: 0,
            months: 0,
            gift_name: String::new(),
            reward_id: String::new(),
            reward_title: String::new(),
            recipients: Vec::new(),
            viewers: 0,
            is_live: false,
            category: String::new(),
            target_id: String::new(),
            mod_action: String::new(),
            duration_secs: 0,
            test: false,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum ConnectionState {
    #[default]
    Disconnected,
    Connecting,
    Connected,
    Reconnecting,
    Error,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct SessionStatus {
    pub logged_in: bool,
    pub username: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct KickStatusSnapshot {
    pub state: ConnectionState,
    pub channel_slug: String,
    pub channel_id: u64,
    pub chatroom_id: u64,
    pub broadcaster_user_id: u64,
    pub is_live: bool,
    pub viewers: u64,
    pub followers: u64,
    pub title: String,
    pub category: String,
    pub started_at: Option<DateTime<Utc>>,
    pub error_message: String,
    pub streamer_session: SessionStatus,
    pub bot_session: SessionStatus,
    pub oauth_connected: bool,
    pub oauth_username: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct LabelSnapshot {
    pub latest_follower: String,
    pub latest_sub: String,
    pub latest_kicks: String,
    pub top_kicks_user: String,
    pub top_kicks_amount: u64,
    pub viewers: u64,
    pub followers: u64,
    pub subs_session: u64,
    pub kicks_session: u64,
    pub uptime_text: String,
    pub now_playing: String,
}
