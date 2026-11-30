pub mod smtc;
pub mod youtube;

use crate::alerts::reward_matches;
use crate::config::MusicConfig;
use crate::events::{EventKind, KickEvent};
use crate::overlay_server::NowPlayingState;
use serde::{Deserialize, Serialize};
use smtc::SmtcTrack;
use std::collections::{HashSet, VecDeque};
use youtube::{YoutubeResolver, YoutubeTrackInfo};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QueuedTrack {
    pub id: String,
    pub video_id: String,
    pub title: String,
    pub author: String,
    pub duration_secs: u64,
    pub thumbnail_url: String,
    pub requested_by: String,
}

#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct MusicSnapshot {
    pub current_request: Option<QueuedTrack>,
    pub request_playing: bool,
    pub queue: Vec<QueuedTrack>,
    pub smtc: NowPlayingState,
    pub active_overlay: NowPlayingState,
    pub skip_votes: usize,
    pub skip_votes_needed: u32,
}

pub struct MusicPlayer {
    resolver: YoutubeResolver,
    current_request: Option<QueuedTrack>,
    request_playing: bool,
    queue: VecDeque<QueuedTrack>,
    skip_voters: HashSet<String>,
    smtc_track: SmtcTrack,
}

impl Default for MusicPlayer {
    fn default() -> Self {
        Self::new()
    }
}

impl MusicPlayer {
    pub fn new() -> Self {
        Self {
            resolver: YoutubeResolver::new(),
            current_request: None,
            request_playing: false,
            queue: VecDeque::new(),
            skip_voters: HashSet::new(),
            smtc_track: SmtcTrack::default(),
        }
    }

    pub fn smtc_track_key(&self) -> Option<String> {
        if !self.smtc_track.active {
            return None;
        }
        Some(format!(
            "{}|{}|{}|{}",
            self.smtc_track.source_app,
            self.smtc_track.title,
            self.smtc_track.artist,
            self.smtc_track.album
        ))
    }

    pub fn update_smtc(&mut self, mut track: SmtcTrack) -> bool {
        if track.cover_unchanged {
            track.cover = self.smtc_track.cover.clone();
        }
        let changed = self.smtc_track.active != track.active
            || self.smtc_track.title != track.title
            || self.smtc_track.artist != track.artist
            || self.smtc_track.album != track.album
            || self.smtc_track.source_app != track.source_app
            || self.smtc_track.is_playing != track.is_playing
            || (!track.cover_unchanged && self.smtc_track.cover.is_some() != track.cover.is_some());
        self.smtc_track = track;
        changed
    }

    pub fn set_request_playing(&mut self, playing: bool) {
        self.request_playing = playing && self.current_request.is_some();
    }

    pub fn current_cover(&self) -> Option<(String, Vec<u8>)> {
        if self.current_request.is_some() && self.request_playing {
            None
        } else {
            self.smtc_track.cover.clone()
        }
    }

    pub fn snapshot(&self, cfg: &MusicConfig, overlay_port: u16, overlay_token: &str) -> MusicSnapshot {
        let smtc_np = NowPlayingState {
            active: self.smtc_track.active,
            title: self.smtc_track.title.clone(),
            artist: self.smtc_track.artist.clone(),
            album: self.smtc_track.album.clone(),
            source: self.smtc_track.source_app.clone(),
            requested_by: String::new(),
            is_playing: self.smtc_track.is_playing,
            has_cover: self.smtc_track.cover.is_some(),
            duration_secs: 0,
            cover_url: if self.smtc_track.cover.is_some() {
                format!("http://127.0.0.1:{overlay_port}/api/music/cover?token={overlay_token}")
            } else {
                String::new()
            },
        };

        let active_overlay = if let Some(req) = &self.current_request {
            if self.request_playing || !smtc_np.active {
                NowPlayingState {
                    active: true,
                    title: req.title.clone(),
                    artist: req.author.clone(),
                    album: String::new(),
                    source: String::from("YouTube Request"),
                    requested_by: req.requested_by.clone(),
                    is_playing: self.request_playing,
                    has_cover: !req.thumbnail_url.is_empty(),
                    duration_secs: req.duration_secs,
                    cover_url: req.thumbnail_url.clone(),
                }
            } else {
                smtc_np.clone()
            }
        } else {
            smtc_np.clone()
        };

        MusicSnapshot {
            current_request: self.current_request.clone(),
            request_playing: self.request_playing,
            queue: self.queue.iter().cloned().collect(),
            smtc: smtc_np,
            active_overlay,
            skip_votes: self.skip_voters.len(),
            skip_votes_needed: cfg.skip_votes_required,
        }
    }

    pub fn now_playing_text(&self, _cfg: &MusicConfig) -> String {
        if let Some(req) = &self.current_request {
            if self.request_playing || !self.smtc_track.active {
                return if req.author.is_empty() {
                    req.title.clone()
                } else {
                    format!("{} - {}", req.author, req.title)
                };
            }
        }
        if !self.smtc_track.active {
            return String::from("Nada sonando");
        }
        if self.smtc_track.artist.is_empty() {
            self.smtc_track.title.clone()
        } else {
            format!("{} - {}", self.smtc_track.artist, self.smtc_track.title)
        }
    }

    pub fn queue_summary(&self) -> String {
        if self.queue.is_empty() {
            return String::from("Cola vacía");
        }
        let preview: Vec<String> = self
            .queue
            .iter()
            .take(3)
            .enumerate()
            .map(|(i, t)| format!("{}. {}", i + 1, t.title))
            .collect();
        format!("{} en cola: {}", self.queue.len(), preview.join(" | "))
    }

    pub async fn resolve_track(&self, query_or_url: &str) -> Result<YoutubeTrackInfo, String> {
        self.resolver
            .resolve(query_or_url)
            .await
            .map_err(|e| e.to_string())
    }

    pub fn enqueue_resolved(
        &mut self,
        info: YoutubeTrackInfo,
        requested_by: &str,
        cfg: &MusicConfig,
        bypass_limits: bool,
    ) -> Result<QueuedTrack, String> {
        if !bypass_limits {
            if self.queue.len() >= cfg.max_queue_size.max(1) {
                return Err(String::from("La cola de canciones está llena."));
            }
            let user_count = self
                .queue
                .iter()
                .filter(|t| t.requested_by.eq_ignore_ascii_case(requested_by))
                .count();
            if user_count >= cfg.max_per_user.max(1) {
                return Err(format!("@{requested_by} ya alcanzó el máximo de pedidos en cola."));
            }
            if cfg.max_duration_seconds > 0
                && info.duration_secs > cfg.max_duration_seconds
            {
                return Err(String::from(
                    "La canción supera la duración máxima permitida.",
                ));
            }
            let hay = format!("{} {}", info.title, info.author).to_lowercase();
            if cfg
                .blocked_terms
                .iter()
                .any(|term| !term.trim().is_empty() && hay.contains(&term.trim().to_lowercase()))
            {
                return Err(String::from("Esa canción coincide con un término bloqueado."));
            }
        }

        let track = QueuedTrack {
            id: uuid::Uuid::new_v4().to_string(),
            video_id: info.video_id,
            title: info.title,
            author: info.author,
            duration_secs: info.duration_secs,
            thumbnail_url: info.thumbnail_url,
            requested_by: requested_by.to_string(),
        };

        if self.current_request.is_none() {
            self.current_request = Some(track.clone());
            self.request_playing = true;
            self.skip_voters.clear();
        } else {
            self.queue.push_back(track.clone());
        }
        Ok(track)
    }

    pub fn advance(&mut self) -> Option<QueuedTrack> {
        self.skip_voters.clear();
        self.current_request = self.queue.pop_front();
        self.request_playing = self.current_request.is_some();
        self.current_request.clone()
    }

    pub fn remove_from_queue(&mut self, id: &str) {
        self.queue.retain(|t| t.id != id);
    }

    pub fn clear_queue(&mut self) {
        self.queue.clear();
    }

    pub fn vote_skip(&mut self, username: &str, is_mod: bool, cfg: &MusicConfig) -> Option<String> {
        self.current_request.as_ref()?;
        if is_mod {
            let next = self.advance();
            return Some(match next {
                Some(t) => format!("Saltado. Ahora suena: {}", t.title),
                None => String::from("Canción saltada. Cola vacía."),
            });
        }
        self.skip_voters.insert(username.to_ascii_lowercase());
        let needed = cfg.skip_votes_required.max(1) as usize;
        if self.skip_voters.len() >= needed {
            let next = self.advance();
            Some(match next {
                Some(t) => format!("Votación completa. Ahora suena: {}", t.title),
                None => String::from("Canción saltada por votación."),
            })
        } else {
            Some(format!(
                "Voto para saltar ({}/{needed}).",
                self.skip_voters.len()
            ))
        }
    }

    pub fn extract_song_request_query<'a>(&self, event: &'a KickEvent, cfg: &MusicConfig) -> Option<&'a str> {
        if !cfg.requests_enabled {
            return None;
        }
        if event.kind == EventKind::Reward {
            if !cfg.reward_match.trim().is_empty()
                && reward_matches(&cfg.reward_match, &event.reward_title, &event.reward_id)
                && !event.message.trim().is_empty()
            {
                return Some(event.message.trim());
            }
            return None;
        }
        if event.kind != EventKind::Chat || !event.user.has_at_least(cfg.min_role) {
            return None;
        }
        let prefix = cfg.request_command.trim();
        if prefix.is_empty() {
            return None;
        }
        let trimmed = event.message.trim();
        let lower = trimmed.to_lowercase();
        let prefix_lower = prefix.to_lowercase();
        if !lower.starts_with(&prefix_lower) {
            return None;
        }
        let rest = &trimmed[prefix.len()..];
        if rest.chars().next().is_some_and(|c| c.is_whitespace()) {
            let query = rest.trim();
            (!query.is_empty()).then_some(query)
        } else {
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn queue_enforces_per_user_limit_and_advances() {
        let mut player = MusicPlayer::new();
        let cfg = MusicConfig {
            max_per_user: 1,
            max_duration_seconds: 300,
            ..Default::default()
        };
        let track = YoutubeTrackInfo {
            video_id: String::from("abc12345678"),
            title: String::from("Superman"),
            author: String::from("Goldfinger"),
            duration_secs: 185,
            thumbnail_url: String::new(),
        };

        assert!(player.enqueue_resolved(track.clone(), "skater", &cfg, false).is_ok());
        // First goes straight to current_request, second enters queue
        assert!(player.enqueue_resolved(track.clone(), "skater", &cfg, false).is_ok());
        // Third exceeds max_per_user=1 in queue
        assert!(player.enqueue_resolved(track, "skater", &cfg, false).is_err());

        let next = player.advance();
        assert!(next.is_some());
        assert!(player.advance().is_none());
    }

    #[test]
    fn unknown_duration_is_not_rejected() {
        let mut player = MusicPlayer::new();
        let cfg = MusicConfig {
            max_duration_seconds: 360,
            ..Default::default()
        };
        let track = YoutubeTrackInfo {
            video_id: String::from("abc12345678"),
            title: String::from("Sin duración"),
            author: String::from("YouTube"),
            duration_secs: 0,
            thumbnail_url: String::new(),
        };
        assert!(player
            .enqueue_resolved(track, "skater", &cfg, false)
            .is_ok());
    }
}
