use serde::Serialize;
use std::collections::VecDeque;
use std::time::{SystemTime, UNIX_EPOCH};

const MAX_ACTIVITY: usize = 200;

/// Registro acotado de lo que hizo (o descartó) KickFlip. Sirve para responder
/// "¿por qué no sonó?" sin tener que mirar la consola.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ActivityEntry {
    pub id: u64,
    pub at: u64,
    pub category: String,
    pub title: String,
    pub detail: String,
    /// `shown`, `skipped`, `info` o `error`.
    pub outcome: String,
}

#[derive(Default)]
pub struct ActivityLog {
    entries: VecDeque<ActivityEntry>,
    next_id: u64,
}

impl ActivityLog {
    pub fn push(
        &mut self,
        category: &str,
        title: impl Into<String>,
        detail: impl Into<String>,
        outcome: &str,
    ) -> ActivityEntry {
        self.next_id = self.next_id.wrapping_add(1);
        let entry = ActivityEntry {
            id: self.next_id,
            at: SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_millis() as u64)
                .unwrap_or_default(),
            category: category.to_string(),
            title: title.into(),
            detail: detail.into(),
            outcome: outcome.to_string(),
        };
        if self.entries.len() >= MAX_ACTIVITY {
            self.entries.pop_front();
        }
        self.entries.push_back(entry.clone());
        entry
    }

    /// Más recientes primero.
    pub fn list(&self, limit: usize) -> Vec<ActivityEntry> {
        let take = limit.clamp(1, MAX_ACTIVITY);
        self.entries.iter().rev().take(take).cloned().collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_the_most_recent_entries_first_and_bounded() {
        let mut log = ActivityLog::default();
        for i in 0..(MAX_ACTIVITY + 5) {
            log.push("alerts", format!("evento {i}"), "detalle", "shown");
        }
        let list = log.list(10);
        assert_eq!(list.len(), 10);
        assert_eq!(list[0].title, format!("evento {}", MAX_ACTIVITY + 4));
        assert_eq!(log.list(MAX_ACTIVITY + 50).len(), MAX_ACTIVITY);
    }
}
