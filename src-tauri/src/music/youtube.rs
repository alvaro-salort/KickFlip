use crate::error::{AppError, AppResult};
use regex::Regex;
use reqwest::header::{HeaderMap, HeaderValue, COOKIE};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::sync::OnceLock;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct YoutubeTrackInfo {
    pub video_id: String,
    pub title: String,
    pub author: String,
    pub duration_secs: u64,
    pub thumbnail_url: String,
}

pub fn extract_youtube_id(input: &str) -> Option<String> {
    let trimmed = input.trim();
    if trimmed.len() == 11
        && trimmed
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        return Some(trimmed.to_string());
    }
    let parsed = url::Url::parse(trimmed).ok()?;
    let host = parsed.host_str()?.to_ascii_lowercase();
    if host == "youtu.be" || host.ends_with(".youtu.be") {
        let seg = parsed.path_segments()?.next()?;
        return (!seg.is_empty()).then(|| seg.chars().take(11).collect());
    }
    if host.contains("youtube.com") {
        if let Some((_, v)) = parsed.query_pairs().find(|(k, _)| k == "v") {
            return (!v.is_empty()).then(|| v.chars().take(11).collect());
        }
        let segs: Vec<&str> = parsed.path_segments()?.collect();
        if segs.len() >= 2 && (segs[0] == "shorts" || segs[0] == "embed" || segs[0] == "live") {
            return (!segs[1].is_empty()).then(|| segs[1].chars().take(11).collect());
        }
    }
    None
}

#[derive(Clone)]
pub struct YoutubeResolver {
    http: reqwest::Client,
}

impl Default for YoutubeResolver {
    fn default() -> Self {
        Self::new()
    }
}

impl YoutubeResolver {
    pub fn new() -> Self {
        let mut headers = HeaderMap::new();
        headers.insert(
            COOKIE,
            HeaderValue::from_static("CONSENT=YES+cb.20210328-17-p0.en+FX+000"),
        );
        let http = reqwest::Client::builder()
            .user_agent("Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/134.0.0.0 Safari/537.36")
            .default_headers(headers)
            .timeout(std::time::Duration::from_secs(10))
            .build()
            .unwrap_or_default();
        Self { http }
    }

    pub async fn resolve(&self, query_or_url: &str) -> AppResult<YoutubeTrackInfo> {
        let clean = query_or_url.trim();
        if clean.is_empty() {
            return Err(AppError::InvalidInput(String::from("empty song query")));
        }

        if let Some(video_id) = extract_youtube_id(clean) {
            return self.fetch_by_id(&video_id).await;
        }
        self.search_first(clean).await
    }

    async fn fetch_by_id(&self, video_id: &str) -> AppResult<YoutubeTrackInfo> {
        let oembed_url = format!(
            "https://www.youtube.com/oembed?url=https://www.youtube.com/watch?v={video_id}&format=json"
        );
        let oembed = self.http.get(&oembed_url).send().await;
        let mut title = String::new();
        let mut author = String::new();
        if let Ok(resp) = oembed {
            if resp.status().is_success() {
                if let Ok(meta) = resp.json::<Value>().await {
                    title = meta
                        .get("title")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_string();
                    author = meta
                        .get("author_name")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_string();
                }
            }
        }

        let watch_html = self.fetch_watch_html(video_id).await;
        if title.is_empty() {
            if let Some(html) = &watch_html {
                title = extract_watch_title(html).unwrap_or_default();
                if author.is_empty() {
                    author = extract_watch_author(html).unwrap_or_default();
                }
            }
        }
        if title.is_empty() {
            return Err(AppError::Music(format!(
                "youtube video not available ({video_id})"
            )));
        }
        let duration_secs = watch_html
            .as_deref()
            .and_then(parse_watch_duration)
            .unwrap_or(0);

        Ok(YoutubeTrackInfo {
            video_id: video_id.to_string(),
            title,
            author: if author.is_empty() {
                String::from("YouTube")
            } else {
                author
            },
            duration_secs,
            thumbnail_url: format!("https://i.ytimg.com/vi/{video_id}/hqdefault.jpg"),
        })
    }

    async fn fetch_watch_html(&self, video_id: &str) -> Option<String> {
        self.http
            .get(format!("https://www.youtube.com/watch?v={video_id}"))
            .send()
            .await
            .ok()?
            .text()
            .await
            .ok()
    }

    async fn search_first(&self, query: &str) -> AppResult<YoutubeTrackInfo> {
        static VIDEO_ID_RE: OnceLock<Regex> = OnceLock::new();
        let re = VIDEO_ID_RE.get_or_init(|| Regex::new(r#""videoId":"([a-zA-Z0-9_-]{11})""#).expect("vid regex"));
        let search_url = format!(
            "https://www.youtube.com/results?search_query={}",
            url::form_urlencoded::byte_serialize(query.as_bytes()).collect::<String>()
        );
        let html = self.http.get(&search_url).send().await?.text().await?;
        let video_id = re
            .captures(&html)
            .and_then(|c| c.get(1))
            .map(|m| m.as_str().to_string())
            .ok_or_else(|| AppError::Music(String::from("no youtube results found")))?;
        self.fetch_by_id(&video_id).await
    }
}

fn parse_watch_duration(html: &str) -> Option<u64> {
    static DUR_RE: OnceLock<Regex> = OnceLock::new();
    let re = DUR_RE.get_or_init(|| Regex::new(r#""lengthSeconds":"(\d+)""#).expect("dur regex"));
    re.captures(html)?
        .get(1)?
        .as_str()
        .parse::<u64>()
        .ok()
}

fn extract_watch_title(html: &str) -> Option<String> {
    static TITLE_RE: OnceLock<Regex> = OnceLock::new();
    static TAG_RE: OnceLock<Regex> = OnceLock::new();
    let re = TITLE_RE.get_or_init(|| {
        Regex::new(r#"(?s)<meta[^>]+property="og:title"[^>]+content="([^"]+)""#)
            .expect("title regex")
    });
    if let Some(raw) = re.captures(html).and_then(|caps| caps.get(1)).map(|m| m.as_str()) {
        return Some(decode_html_entities(raw));
    }
    let tag_re = TAG_RE.get_or_init(|| {
        Regex::new(r"(?s)<title>([^<]+)</title>").expect("title tag regex")
    });
    let raw = tag_re.captures(html)?.get(1)?.as_str();
    Some(decode_html_entities(raw))
}

fn extract_watch_author(html: &str) -> Option<String> {
    static AUTHOR_RE: OnceLock<Regex> = OnceLock::new();
    let re = AUTHOR_RE.get_or_init(|| {
        Regex::new(r#"(?s)"author":"([^"]+)""#).expect("author regex")
    });
    let raw = re.captures(html)?.get(1)?.as_str();
    Some(decode_html_entities(raw))
}

fn decode_html_entities(raw: &str) -> String {
    raw.replace("&amp;", "&")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extract_youtube_id_supports_watch_short_and_music_urls() {
        assert_eq!(
            extract_youtube_id("https://www.youtube.com/watch?v=dQw4w9WgXcQ&t=5s").as_deref(),
            Some("dQw4w9WgXcQ")
        );
        assert_eq!(
            extract_youtube_id("https://youtu.be/dQw4w9WgXcQ").as_deref(),
            Some("dQw4w9WgXcQ")
        );
        assert_eq!(
            extract_youtube_id("https://music.youtube.com/watch?v=dQw4w9WgXcQ").as_deref(),
            Some("dQw4w9WgXcQ")
        );
        assert_eq!(extract_youtube_id("not a url"), None);
    }
}
