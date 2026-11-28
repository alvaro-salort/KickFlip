use sha2::{Digest, Sha256};
use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, SystemTime};
use tokio::sync::Mutex;

const MAX_MEM_ENTRIES: usize = 50;
const MAX_MEM_BYTES: usize = 15 * 1024 * 1024;
const MAX_DISK_ENTRIES: usize = 150;
const MAX_DISK_BYTES: usize = 40 * 1024 * 1024;
const DISK_TTL_SECS: u64 = 24 * 60 * 60;

#[derive(Default)]
struct MemLru {
    order: VecDeque<String>,
    map: HashMap<String, Vec<u8>>,
    total_bytes: usize,
}

impl MemLru {
    fn get(&mut self, key: &str) -> Option<Vec<u8>> {
        let bytes = self.map.get(key)?.clone();
        self.order.retain(|k| k != key);
        self.order.push_back(key.to_string());
        Some(bytes)
    }

    fn insert(&mut self, key: String, bytes: Vec<u8>) {
        if bytes.is_empty() || bytes.len() > MAX_MEM_BYTES {
            return;
        }
        if let Some(prev) = self.map.remove(&key) {
            self.total_bytes = self.total_bytes.saturating_sub(prev.len());
            self.order.retain(|k| k != &key);
        }
        while self.map.len() >= MAX_MEM_ENTRIES || self.total_bytes + bytes.len() > MAX_MEM_BYTES {
            let Some(oldest) = self.order.pop_front() else {
                break;
            };
            if let Some(removed) = self.map.remove(&oldest) {
                self.total_bytes = self.total_bytes.saturating_sub(removed.len());
            }
        }
        self.total_bytes += bytes.len();
        self.order.push_back(key.clone());
        self.map.insert(key, bytes);
    }

    fn clear(&mut self) {
        self.order.clear();
        self.map.clear();
        self.total_bytes = 0;
    }
}

pub struct TtsAudioCache {
    cache_dir: PathBuf,
    mem: Mutex<MemLru>,
    writes_since_prune: AtomicUsize,
}

impl TtsAudioCache {
    pub fn new(cache_dir: PathBuf) -> Self {
        Self {
            cache_dir,
            mem: Mutex::new(MemLru::default()),
            writes_since_prune: AtomicUsize::new(0),
        }
    }

    pub fn build_key(provider: &str, voice: &str, model: &str, speed: f32, pitch: i32, text: &str) -> String {
        let mut hasher = Sha256::new();
        hasher.update(provider.as_bytes());
        hasher.update(b"|");
        hasher.update(voice.as_bytes());
        hasher.update(b"|");
        hasher.update(model.as_bytes());
        hasher.update(b"|");
        hasher.update(format!("{speed:.2}|{pitch}|{text}").as_bytes());
        hex::encode(hasher.finalize())
    }

    pub async fn get(&self, key: &str) -> Option<Vec<u8>> {
        if let Some(hit) = self.mem.lock().await.get(key) {
            return Some(hit);
        }
        let path = self.cache_dir.join(format!("{key}.mp3"));
        let Ok(meta) = tokio::fs::metadata(&path).await else {
            return None;
        };
        if let Ok(modified) = meta.modified() {
            if SystemTime::now()
                .duration_since(modified)
                .unwrap_or(Duration::ZERO)
                > Duration::from_secs(DISK_TTL_SECS)
            {
                let _ = tokio::fs::remove_file(&path).await;
                return None;
            }
        }
        let Ok(bytes) = tokio::fs::read(&path).await else {
            return None;
        };
        if bytes.is_empty() {
            return None;
        }
        self.mem.lock().await.insert(key.to_string(), bytes.clone());
        Some(bytes)
    }

    pub async fn put(&self, key: &str, bytes: &[u8]) {
        if bytes.is_empty() {
            return;
        }
        self.mem.lock().await.insert(key.to_string(), bytes.to_vec());

        let dir = self.cache_dir.clone();
        let file = dir.join(format!("{key}.mp3"));
        let tmp = dir.join(format!("{key}.{}.tmp", uuid::Uuid::new_v4().simple()));
        if tokio::fs::create_dir_all(&dir).await.is_ok()
            && tokio::fs::write(&tmp, bytes).await.is_ok()
        {
            if tokio::fs::rename(&tmp, &file).await.is_err() {
                let _ = tokio::fs::remove_file(&tmp).await;
            } else if self
                .writes_since_prune
                .fetch_add(1, Ordering::Relaxed)
                .is_multiple_of(16)
            {
                let prune_dir = dir.clone();
                tokio::spawn(async move {
                    prune_disk_dir(&prune_dir).await;
                });
            }
        }
    }

    pub async fn clear(&self) {
        self.mem.lock().await.clear();
        if let Ok(mut entries) = tokio::fs::read_dir(&self.cache_dir).await {
            while let Ok(Some(entry)) = entries.next_entry().await {
                if entry.path().extension().and_then(|s| s.to_str()) == Some("mp3") {
                    let _ = tokio::fs::remove_file(entry.path()).await;
                }
            }
        }
    }
}

async fn prune_disk_dir(dir: &Path) {
    let Ok(mut rd) = tokio::fs::read_dir(dir).await else {
        return;
    };
    let mut items: Vec<(PathBuf, u64, SystemTime)> = Vec::new();
    let mut total = 0u64;
    let now = SystemTime::now();

    while let Ok(Some(entry)) = rd.next_entry().await {
        let path = entry.path();
        if path.extension().and_then(|s| s.to_str()) != Some("mp3") {
            continue;
        }
        let Ok(meta) = entry.metadata().await else {
            continue;
        };
        let modified = meta.modified().unwrap_or(now);
        if now.duration_since(modified).unwrap_or(Duration::ZERO) > Duration::from_secs(DISK_TTL_SECS) {
            let _ = tokio::fs::remove_file(&path).await;
            continue;
        }
        let len = meta.len();
        total += len;
        items.push((path, len, modified));
    }

    if items.len() <= MAX_DISK_ENTRIES && total <= MAX_DISK_BYTES as u64 {
        return;
    }
    items.sort_by_key(|item| item.2);
    let mut remaining = items.len();
    for (path, len, _) in items {
        if remaining <= MAX_DISK_ENTRIES && total <= MAX_DISK_BYTES as u64 {
            break;
        }
        if tokio::fs::remove_file(&path).await.is_ok() {
            total = total.saturating_sub(len);
            remaining = remaining.saturating_sub(1);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn tts_cache_stores_and_retrieves_from_memory_and_disk() {
        let dir = tempfile::tempdir().expect("tempdir");
        let cache = TtsAudioCache::new(dir.path().to_path_buf());
        let key = TtsAudioCache::build_key("edge", "es-AR-TomasNeural", "", 1.0, 0, "hola");

        cache.put(&key, b"fake-mp3-bytes").await;
        let hit = cache.get(&key).await.expect("hit");
        assert_eq!(hit, b"fake-mp3-bytes");

        cache.mem.lock().await.clear();
        let disk_hit = cache.get(&key).await.expect("disk hit");
        assert_eq!(disk_hit, b"fake-mp3-bytes");
    }
}
