use crate::error::{AppError, AppResult};
use serde::{Deserialize, Serialize};
use serde_json::Value;

const FISH_API_BASE: &str = "https://api.fish.audio";
pub const DEFAULT_FISH_MODEL: &str = "s2.1-pro-free";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VoiceInfo {
    pub id: String,
    pub provider: String,
    pub name: String,
    pub category: String,
    pub languages: Vec<String>,
    pub description: String,
    pub sample_url: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct KeyValidationResult {
    pub valid: bool,
    pub credit: Option<f64>,
    pub message: String,
}

pub fn curated_fish_voices() -> Vec<VoiceInfo> {
    vec![
        ("47d00a02c75f47b7877fe925ab66b5f2", "Babidi", "characters", "Voz clásica de Babidi en español, aguda y expresiva.", ""),
        ("9f850ee9ada24b20a6866825eaefd3f8", "Goku (Latino)", "characters", "Voz clásica de anime en español latino.", "https://platform.r2.fish.audio/task/66265341eb22496e970f39078a9225da.mp3"),
        ("bcdc2d4b044d4a6992d9260ce16715eb", "Loquendo Clásico", "characters", "Voz estilo Loquendo para memes y directos.", "https://platform.r2.fish.audio/task/2f7c9024036f484b82d65947026c3091.mp3"),
        ("3f45a7fd7a614655a61eb7027b955783", "Voz de Locutor", "everyday", "Locutor español con tono grave y claro.", "https://platform.r2.fish.audio/task/9c0265a65e544536abbd8176e0d9214f.mp3"),
        ("35929683c49c4ec0bf779dc07d22620b", "Chica (Español)", "everyday", "Voz femenina joven y natural en español.", "https://platform.r2.fish.audio/task/f2314568bc764d01bbc6056d4ccb84ed.mp3"),
        ("8d2c17a9b26d4d83888ea67a1ee565b2", "Valentino Narrador", "everyday", "Narración pausada y profunda en español.", "https://platform.r2.fish.audio/task/59ce7df6935c42249759327ddf70f37b.mp3"),
        ("acc8237220d8470985ec9be6c4c480a9", "Hatsune Miku", "singing", "Voz aguda estilo idol virtual.", "https://platform.r2.fish.audio/task/543841a007194d9381029bedff4a82d2.mp3"),
        ("0118a35dcb604837abe7961a43e13ba8", "Kasane Teto (Español)", "singing", "Voz expresiva estilo synth vocal en español.", "https://platform.r2.fish.audio/task/41030975301c444c9b33961541dc27b8.mp3"),
        ("4f7b3d2243ae422a8e4bd061abfb0fd6", "L-gang (Acento Urbano)", "accents", "Voz con acento urbano en español.", "https://platform.r2.fish.audio/task/d5dc752042fe49bbaf389afdb1d10568.mp3"),
    ]
    .into_iter()
    .map(|(id, name, cat, desc, sample)| VoiceInfo {
        id: id.to_string(),
        provider: String::from("fishAudio"),
        name: name.to_string(),
        category: cat.to_string(),
        languages: vec![String::from("es")],
        description: desc.to_string(),
        sample_url: sample.to_string(),
    })
    .collect()
}

pub struct FishAudioClient {
    http: reqwest::Client,
}

impl FishAudioClient {
    pub fn new() -> Self {
        let http = reqwest::Client::builder()
            .use_native_tls()
            .timeout(std::time::Duration::from_secs(12))
            .build()
            .unwrap_or_default();
        Self { http }
    }

    pub async fn validate_api_key(&self, api_key: &str) -> KeyValidationResult {
        let clean = api_key.trim();
        if clean.is_empty() {
            return KeyValidationResult {
                valid: false,
                credit: None,
                message: String::from("Ingresá tu API Key de Fish Audio."),
            };
        }
        let resp = self
            .http
            .get(format!("{FISH_API_BASE}/wallet/self/api-credit"))
            .bearer_auth(clean)
            .send()
            .await;

        match resp {
            Ok(r) if r.status().is_success() => {
                let data: Value = r.json().await.unwrap_or(Value::Null);
                let credit = data
                    .get("credit")
                    .or_else(|| data.get("balance"))
                    .and_then(Value::as_f64);
                KeyValidationResult {
                    valid: true,
                    credit,
                    message: String::from("API Key válida y conectada a Fish Audio."),
                }
            }
            Ok(r) if r.status().as_u16() == 401 || r.status().as_u16() == 403 => KeyValidationResult {
                valid: false,
                credit: None,
                message: String::from("La API Key de Fish Audio no es válida."),
            },
            Ok(r) => KeyValidationResult {
                valid: false,
                credit: None,
                message: format!("Fish Audio respondió HTTP {}.", r.status()),
            },
            Err(err) => KeyValidationResult {
                valid: false,
                credit: None,
                message: format!("Error de red con Fish Audio: {err}"),
            },
        }
    }

    pub async fn search_voices(&self, api_key: &str, query: &str, language: &str) -> Vec<VoiceInfo> {
        let mut voices = curated_fish_voices();
        let clean_q = query.trim().to_ascii_lowercase();
        if !clean_q.is_empty() {
            voices.retain(|v| {
                v.name.to_ascii_lowercase().contains(&clean_q)
                    || v.description.to_ascii_lowercase().contains(&clean_q)
            });
        }
        let clean_lang = language.trim().to_ascii_lowercase();
        if !clean_lang.is_empty() {
            voices.retain(|v| {
                v.languages
                    .iter()
                    .any(|l| l.eq_ignore_ascii_case(&clean_lang))
            });
        }

        let key = api_key.trim();
        if key.is_empty() {
            return voices;
        }

        let mut params = vec![("page_size", "24"), ("page_number", "1"), ("sort_by", "task_count")];
        if !query.trim().is_empty() {
            params.push(("title", query.trim()));
        }
        if !language.trim().is_empty() {
            params.push(("language", language.trim()));
        }

        let Ok(resp) = self
            .http
            .get(format!("{FISH_API_BASE}/model"))
            .bearer_auth(key)
            .query(&params)
            .send()
            .await
        else {
            return voices;
        };
        if !resp.status().is_success() {
            return voices;
        }
        let Ok(data) = resp.json::<Value>().await else {
            return voices;
        };
        let Some(items) = data.get("items").and_then(Value::as_array) else {
            return voices;
        };

        for item in items {
            let Some(id) = item.get("_id").and_then(Value::as_str) else {
                continue;
            };
            if voices.iter().any(|v| v.id == id) {
                continue;
            }
            let name = item.get("title").and_then(Value::as_str).unwrap_or(id);
            let desc = item.get("description").and_then(Value::as_str).unwrap_or("");
            let sample = item
                .get("samples")
                .and_then(Value::as_array)
                .and_then(|s| s.first())
                .and_then(|s| s.get("audio"))
                .and_then(Value::as_str)
                .unwrap_or("");
            let langs: Vec<String> = item
                .get("languages")
                .and_then(Value::as_array)
                .map(|arr| {
                    arr.iter()
                        .filter_map(Value::as_str)
                        .map(ToString::to_string)
                        .collect()
                })
                .unwrap_or_default();
            if !clean_lang.is_empty()
                && !langs.is_empty()
                && !langs.iter().any(|l| l.eq_ignore_ascii_case(&clean_lang))
            {
                continue;
            }

            voices.push(VoiceInfo {
                id: id.to_string(),
                provider: String::from("fishAudio"),
                name: name.chars().take(80).collect(),
                category: String::from("community"),
                languages: langs,
                description: desc.chars().take(160).collect(),
                sample_url: sample.to_string(),
            });
        }
        voices
    }

    pub async fn synthesize(
        &self,
        api_key: &str,
        reference_id: &str,
        model: &str,
        speed: f32,
        text: &str,
    ) -> AppResult<Vec<u8>> {
        let key = api_key.trim();
        if key.is_empty() {
            return Err(AppError::Tts(String::from("missing fish audio api key")));
        }
        let clean_model = if model.trim().is_empty() {
            DEFAULT_FISH_MODEL
        } else {
            model.trim()
        };

        let body = serde_json::json!({
            "text": text,
            "reference_id": reference_id.trim(),
            "format": "mp3",
            "mp3_bitrate": 128,
            "normalize": true,
            "latency": "balanced",
            "prosody": {
                "speed": speed.clamp(0.5, 2.0),
                "volume": 0
            }
        });

        let resp = self
            .http
            .post(format!("{FISH_API_BASE}/v1/tts"))
            .bearer_auth(key)
            .header("model", clean_model)
            .json(&body)
            .send()
            .await?;

        if !resp.status().is_success() {
            let status = resp.status();
            let body = resp.text().await.unwrap_or_default();
            let detail = body.chars().take(200).collect::<String>();
            return Err(AppError::Tts(format!(
                "fish audio http {status}: {detail}"
            )));
        }
        let bytes = resp.bytes().await?;
        if bytes.is_empty() {
            return Err(AppError::Tts(String::from("fish audio returned empty audio")));
        }
        Ok(bytes.to_vec())
    }
}

impl Default for FishAudioClient {
    fn default() -> Self {
        Self::new()
    }
}
