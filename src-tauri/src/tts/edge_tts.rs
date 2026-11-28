use crate::error::{AppError, AppResult};
use crate::tts::fish_audio::VoiceInfo;
use chrono::{DateTime, Utc};
use futures_util::{SinkExt, StreamExt};
use std::sync::atomic::{AtomicI64, Ordering};
use tokio::net::TcpStream;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::{connect_async, MaybeTlsStream, WebSocketStream};

// shortcut: relies on Microsoft Edge ReadAloud public WebSocket token/version; falls back to WebSpeech if rotated or blocked
const EDGE_TRUSTED_CLIENT_TOKEN: &str = "6A5AA1D4EAFF4E9FB37E23D68491D6F4";
const EDGE_CHROMIUM_FULL_VERSION: &str = "143.0.3650.75";
const EDGE_CHROMIUM_MAJOR_VERSION: &str = "143";
const EDGE_SEC_MS_GEC_VERSION: &str = "2-143.0.3650.75";
const WIN_EPOCH_OFFSET_SECS: i64 = 11_644_473_600;

const SHA256_INITIAL: [u32; 8] = [
    0x6A09E667, 0xBB67AE85, 0x3C6EF372, 0xA54FF53A,
    0x510E527F, 0x9B05688C, 0x1F83D9AB, 0x5BE0CD19,
];

const SHA256_STATE: [u32; 8] = [
    0xFD9FBEA2, 0x91243CE7, 0xBE499094, 0xCD2E1E0A,
    0x6C006F49, 0x04BD35AB, 0xFEB0A7E4, 0x03EFFBD2,
];

const SHA256_SCHEDULE: [u32; 14] = [
    0xEB24BF9E, 0x1558691F, 0xA0C09EE2, 0x0CFA32BA,
    0xA622EE8C, 0xD1DD9491, 0xC0DD25A0, 0xF9E70AB6,
    0xF0C31573, 0x7058CE4E, 0x7188E606, 0x00E5AB33,
    0xD258B060, 0x72766564,
];

const SHA256_ROUND_CONSTANTS: [u32; 64] = [
    0x428A2F98, 0x71374491, 0xB5C0FBCF, 0xE9B5DBA5, 0x3956C25B, 0x59F111F1, 0x923F82A4, 0xAB1C5ED5,
    0xD807AA98, 0x12835B01, 0x243185BE, 0x550C7DC3, 0x72BE5D74, 0x80DEB1FE, 0x9BDC06A7, 0xC19BF174,
    0xE49B69C1, 0xEFBE4786, 0x0FC19DC6, 0x240CA1CC, 0x2DE92C6F, 0x4A7484AA, 0x5CB0A9DC, 0x76F988DA,
    0x983E5152, 0xA831C66D, 0xB00327C8, 0xBF597FC7, 0xC6E00BF3, 0xD5A79147, 0x06CA6351, 0x14292967,
    0x27B70A85, 0x2E1B2138, 0x4D2C6DFC, 0x53380D13, 0x650A7354, 0x766A0ABB, 0x81C2C92E, 0x92722C85,
    0xA2BFE8A1, 0xA81A664B, 0xC24B8B70, 0xC76C51A3, 0xD192E819, 0xD6990624, 0xF40E3585, 0x106AA070,
    0x19A4C116, 0x1E376C08, 0x2748774C, 0x34B0BCB5, 0x391C0CB3, 0x4ED8AA4A, 0x5B9CCA4F, 0x682E6FF3,
    0x748F82EE, 0x78A5636F, 0x84C87814, 0x8CC70208, 0x90BEFFFA, 0xA4506CEB, 0xBEF9A3F7, 0xC67178F2,
];

const SHA256_ADJUSTMENT: u32 = 0xC9DC06A7;
const SHA256_SIGMA0_ADJUSTMENT: u32 = 0x059C0B80;
const SHA256_SIGMA1_ADJUSTMENT: u32 = 0x000B92C0;

const CS64_COEFFICIENTS: [(u32, u32); 14] = [
    (0xE82E91B1, 0xB32700D0),
    (0x44DE24C6, 0x88DFF51D),
    (0x3BEB65BC, 0x29514038),
    (0xC89C5933, 0xB328CBDF),
    (0x8D1EC211, 0xD405B4D5),
    (0x314EF5D5, 0x26E55F3C),
    (0xE92491B1, 0x607801C6),
    (0xF0A5B9D5, 0x82B2C1FB),
    (0x06064CF3, 0xFA51A3DA),
    (0xDA79FA60, 0x207CC464),
    (0xBED20560, 0x3C3C74F3),
    (0x89F9C9F8, 0xD2D14B61),
    (0x35FA38C6, 0xBB04A2C1),
    (0xCB49E3C6, 0xC5626167),
];

const CS64_FACTOR: u32 = 0x82893933;
const CS64_ADJUSTMENT0: u32 = 0xF2F90B1A;
const CS64_ADJUSTMENT1: u32 = 0x0B1A0000;

pub fn curated_edge_voices() -> Vec<VoiceInfo> {
    vec![
        ("es-AR-TomasNeural", "Tomás (Argentina)", "es", "Voz masculina natural rioplatense."),
        ("es-AR-ElenaNeural", "Elena (Argentina)", "es", "Voz femenina natural rioplatense."),
        ("es-MX-JorgeNeural", "Jorge (México)", "es", "Voz masculina clara español latino."),
        ("es-MX-DaliaNeural", "Dalia (México)", "es", "Voz femenina expresiva español latino."),
        ("es-ES-AlvaroNeural", "Álvaro (España)", "es", "Voz masculina castellana."),
        ("es-ES-ElviraNeural", "Elvira (España)", "es", "Voz femenina castellana."),
        ("es-CO-SalomeNeural", "Salomé (Colombia)", "es", "Voz femenina colombiana."),
        ("es-CL-LorenzoNeural", "Lorenzo (Chile)", "es", "Voz masculina chilena."),
        ("en-US-GuyNeural", "Guy (English US)", "en", "Natural US English male voice."),
        ("en-US-JennyNeural", "Jenny (English US)", "en", "Natural US English female voice."),
    ]
    .into_iter()
    .map(|(id, name, lang, desc)| VoiceInfo {
        id: id.to_string(),
        provider: String::from("edgeNeural"),
        name: name.to_string(),
        category: String::from("neural"),
        languages: vec![lang.to_string()],
        description: desc.to_string(),
        sample_url: String::new(),
    })
    .collect()
}

pub struct EdgeTtsClient {
    clock_skew_secs: AtomicI64,
}

impl EdgeTtsClient {
    pub fn new() -> Self {
        Self {
            clock_skew_secs: AtomicI64::new(0),
        }
    }

    fn adjusted_unix_secs(&self) -> i64 {
        Utc::now().timestamp() + self.clock_skew_secs.load(Ordering::Relaxed)
    }

    fn build_ws_request(
        &self,
    ) -> AppResult<tokio_tungstenite::tungstenite::handshake::client::Request> {
        let sec_ms_gec = generate_sec_ms_gec_v2(self.adjusted_unix_secs());
        let conn_id = uuid::Uuid::new_v4().simple().to_string();
        let url = format!(
            "wss://speech.platform.bing.com/consumer/speech/synthesize/readaloud/edge/v1?TrustedClientToken={EDGE_TRUSTED_CLIENT_TOKEN}&ConnectionId={conn_id}&Sec-MS-GEC={sec_ms_gec}&Sec-MS-GEC-Version={EDGE_SEC_MS_GEC_VERSION}"
        );

        let mut request = url
            .into_client_request()
            .map_err(|err| AppError::Tts(format!("edge tts request build failed: {err}")))?;
        let headers = request.headers_mut();
        let muid = generate_muid();
        let user_agent = format!(
            "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/{EDGE_CHROMIUM_MAJOR_VERSION}.0.0.0 Safari/537.36 Edg/{EDGE_CHROMIUM_MAJOR_VERSION}.0.0.0"
        );
        let pairs = [
            ("Pragma", "no-cache"),
            ("Cache-Control", "no-cache"),
            ("Origin", "chrome-extension://jdiccldimpdaibmpdkjnbmckianbfold"),
            ("User-Agent", user_agent.as_str()),
            ("Accept-Encoding", "gzip, deflate, br, zstd"),
            ("Accept-Language", "en-US,en;q=0.9"),
            ("Cookie", &format!("muid={muid};")),
        ];
        for (name, value) in pairs {
            let parsed_name =
                tokio_tungstenite::tungstenite::http::header::HeaderName::from_bytes(name.as_bytes())
                    .map_err(|err| AppError::Tts(format!("invalid header name {name}: {err}")))?;
            let parsed_value = value
                .parse()
                .map_err(|err| AppError::Tts(format!("invalid header {name}: {err}")))?;
            headers.insert(parsed_name, parsed_value);
        }
        Ok(request)
    }

    async fn connect_ws(&self) -> AppResult<WebSocketStream<MaybeTlsStream<TcpStream>>> {
        for attempt in 0..2 {
            let request = self.build_ws_request()?;
            let result = tokio::time::timeout(
                std::time::Duration::from_secs(10),
                connect_async(request),
            )
            .await
            .map_err(|_| AppError::Tts(String::from("edge tts handshake timeout")))?;

            match result {
                Ok((stream, _)) => return Ok(stream),
                Err(tokio_tungstenite::tungstenite::Error::Http(resp))
                    if attempt == 0 && resp.status().as_u16() == 403 =>
                {
                    if let Some(server_secs) = resp
                        .headers()
                        .get("date")
                        .and_then(|v| v.to_str().ok())
                        .and_then(parse_http_date)
                    {
                        let skew = server_secs - Utc::now().timestamp();
                        self.clock_skew_secs.store(skew, Ordering::Relaxed);
                        continue;
                    }
                    return Err(AppError::Tts(format!(
                        "edge tts connect failed: HTTP error: {} (no server Date header)",
                        resp.status()
                    )));
                }
                Err(err) => {
                    return Err(AppError::Tts(format!("edge tts connect failed: {err}")));
                }
            }
        }
        Err(AppError::Tts(String::from("edge tts connect failed after clock skew retry")))
    }

    pub async fn synthesize(
        &self,
        voice_id: &str,
        speed: f32,
        pitch: i32,
        text: &str,
    ) -> AppResult<Vec<u8>> {
        let clean_voice = if voice_id.trim().is_empty() {
            "es-AR-TomasNeural"
        } else {
            voice_id.trim()
        };

        let stream = self.connect_ws().await?;
        let (mut write, mut read) = stream.split();

        let timestamp = js_utc_timestamp();
        let config_msg = format!(
            "X-Timestamp:{timestamp}\r\n\
             Content-Type:application/json; charset=utf-8\r\n\
             Path:speech.config\r\n\r\n\
             {{\"context\":{{\"synthesis\":{{\"audio\":{{\"metadataoptions\":{{\"sentenceBoundaryEnabled\":\"false\",\"wordBoundaryEnabled\":\"false\"}},\"outputFormat\":\"audio-24khz-48kbitrate-mono-mp3\"}}}}}}}}\r\n"
        );
        tokio::time::timeout(
            std::time::Duration::from_secs(8),
            write.send(Message::Text(config_msg.into())),
        )
        .await
        .map_err(|_| AppError::Tts(String::from("edge tts config send timed out")))?
        .map_err(|err| AppError::Tts(format!("edge tts config send failed: {err}")))?;

        let req_id = uuid::Uuid::new_v4().simple().to_string();
        let ssml = build_ssml(clean_voice, speed, pitch, text);
        let ssml_msg = format!(
            "X-RequestId:{req_id}\r\nContent-Type:application/ssml+xml\r\nX-Timestamp:{timestamp}Z\r\nPath:ssml\r\n\r\n{ssml}"
        );
        tokio::time::timeout(
            std::time::Duration::from_secs(8),
            write.send(Message::Text(ssml_msg.into())),
        )
        .await
        .map_err(|_| AppError::Tts(String::from("edge tts ssml send timed out")))?
        .map_err(|err| AppError::Tts(format!("edge tts ssml send failed: {err}")))?;

        let mut audio = Vec::new();
        let mut saw_turn_end = false;
        let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(12);

        while tokio::time::Instant::now() < deadline {
            let next_msg = tokio::time::timeout(std::time::Duration::from_secs(8), read.next()).await;
            match next_msg {
                Ok(Some(Ok(Message::Binary(bin)))) => {
                    if bin.len() > 2 {
                        let header_len = u16::from_be_bytes([bin[0], bin[1]]) as usize;
                        let payload_start = 2 + header_len;
                        if payload_start < bin.len() {
                            let header = String::from_utf8_lossy(&bin[2..payload_start]);
                            if header.contains("Path:audio")
                                || header.contains("Content-Type:audio/mpeg")
                            {
                                audio.extend_from_slice(&bin[payload_start..]);
                            }
                        }
                    }
                }
                Ok(Some(Ok(Message::Text(txt)))) => {
                    if txt.contains("Path:turn.end") {
                        saw_turn_end = true;
                        break;
                    }
                }
                Ok(Some(Ok(Message::Close(_)))) | Ok(None) => break,
                Ok(Some(Err(err))) => {
                    return Err(AppError::Tts(format!("edge tts stream error: {err}")));
                }
                Err(_) => return Err(AppError::Tts(String::from("edge tts timed out waiting for audio"))),
                _ => {}
            }
        }

        if !saw_turn_end {
            return Err(AppError::Tts(String::from("edge tts stream truncated before turn.end")));
        }
        if audio.is_empty() {
            return Err(AppError::Tts(format!(
                "edge tts returned empty audio (client {EDGE_CHROMIUM_FULL_VERSION})"
            )));
        }
        Ok(audio)
    }
}

impl Default for EdgeTtsClient {
    fn default() -> Self {
        Self::new()
    }
}

fn js_utc_timestamp() -> String {
    Utc::now()
        .format("%a %b %d %Y %H:%M:%S GMT+0000 (Coordinated Universal Time)")
        .to_string()
}

fn parse_http_date(raw: &str) -> Option<i64> {
    DateTime::parse_from_rfc2822(raw.trim())
        .ok()
        .map(|dt| dt.timestamp())
}

fn generate_muid() -> String {
    uuid::Uuid::new_v4()
        .simple()
        .to_string()
        .to_ascii_uppercase()
}

fn build_ssml(voice_id: &str, speed: f32, pitch: i32, text: &str) -> String {
    let rate_pct = ((speed.clamp(0.5, 2.0) - 1.0) * 100.0).round() as i32;
    let rate_str = if rate_pct >= 0 {
        format!("+{rate_pct}%")
    } else {
        format!("{rate_pct}%")
    };
    let pitch_clamped = pitch.clamp(-50, 50);
    let pitch_str = if pitch_clamped >= 0 {
        format!("+{pitch_clamped}Hz")
    } else {
        format!("{pitch_clamped}Hz")
    };
    let lang_parts: Vec<&str> = voice_id.split('-').collect();
    let ssml_lang = if lang_parts.len() >= 2 {
        format!("{}-{}", lang_parts[0], lang_parts[1])
    } else {
        String::from("es-AR")
    };
    let safe_voice = escape_xml(voice_id);
    let safe_lang = escape_xml(&ssml_lang);
    let escaped = escape_xml(text);
    format!(
        "<speak version='1.0' xmlns='http://www.w3.org/2001/10/synthesis' xml:lang='{safe_lang}'><voice name='{safe_voice}'><prosody pitch='{pitch_str}' rate='{rate_str}' volume='+0%'>{escaped}</prosody></voice></speak>"
    )
}

fn escape_xml(raw: &str) -> String {
    raw.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

fn generate_sec_ms_gec_v2(unix_secs: i64) -> String {
    let mut ticks = (unix_secs + WIN_EPOCH_OFFSET_SECS).max(0) as u64;
    ticks -= ticks % 300;
    let win_ticks = ticks * 10_000_000;
    let token_input = format!("{win_ticks}{EDGE_TRUSTED_CLIENT_TOKEN}");
    let digest = sha256_digest(token_input.as_bytes());
    let (cs_a, cs_b) = cs64_digest(token_input.as_bytes(), &digest);
    let mut cs_bytes = [0u8; 8];
    cs_bytes[0..4].copy_from_slice(&cs_a.to_le_bytes());
    cs_bytes[4..8].copy_from_slice(&cs_b.to_le_bytes());
    format!("{}-{}", hex::encode_upper(cs_bytes), hex::encode_upper(digest))
}

#[inline]
fn sigma0(x: u32) -> u32 {
    x.rotate_right(7) ^ x.rotate_right(18) ^ (x >> 3)
}

#[inline]
fn sigma1(x: u32) -> u32 {
    x.rotate_right(17) ^ x.rotate_right(19) ^ (x >> 10)
}

fn expand_sha256_schedule(words: &mut [u32; 64], first_word: usize) {
    for i in first_word..64 {
        words[i] = sigma1(words[i - 2])
            .wrapping_add(words[i - 7])
            .wrapping_add(sigma0(words[i - 15]))
            .wrapping_add(words[i - 16]);
    }
}

fn sha256_rounds(mut state: [u32; 8], words: &[u32; 64], first_round: usize) -> [u32; 8] {
    let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = state;
    for i in first_round..64 {
        let k = if first_round == 14 && i == 14 {
            SHA256_ADJUSTMENT
        } else {
            SHA256_ROUND_CONSTANTS[i]
        };
        let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
        let ch = g ^ (e & (f ^ g));
        let t1 = h
            .wrapping_add(s1)
            .wrapping_add(ch)
            .wrapping_add(k)
            .wrapping_add(words[i]);
        let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
        let maj = (a & b) | (c & (a | b));
        let t2 = s0.wrapping_add(maj);

        h = g;
        g = f;
        f = e;
        e = d.wrapping_add(t1);
        d = c;
        c = b;
        b = a;
        a = t1.wrapping_add(t2);
    }
    state = [a, b, c, d, e, f, g, h];
    state
}

fn sha256_init(salt: &[u8]) -> [u32; 8] {
    let mut words = [0u32; 64];
    words[14] = u32::from_be_bytes([0, salt[0], salt[1], salt[2]]);
    words[15] = u32::from_be_bytes([salt[3], salt[4], salt[5], salt[6]]);

    for i in 16..30 {
        let mut value = SHA256_SCHEDULE[i - 16];
        let s1 = if i == 16 {
            sigma1(words[i - 2]) ^ SHA256_SIGMA1_ADJUSTMENT
        } else {
            sigma1(words[i - 2])
        };
        value = value.wrapping_add(s1);
        if i >= 21 {
            value = value.wrapping_add(words[i - 7]);
        }
        if i >= 29 {
            let s0 = if i == 29 {
                sigma0(words[i - 15]) ^ SHA256_SIGMA0_ADJUSTMENT
            } else {
                sigma0(words[i - 15])
            };
            value = value.wrapping_add(s0);
        }
        words[i] = value;
    }

    words[30] = sigma1(words[28])
        .wrapping_add(words[23])
        .wrapping_add(sigma0(words[15]))
        .wrapping_add(words[14])
        .wrapping_add(SHA256_ADJUSTMENT)
        .wrapping_sub(SHA256_ROUND_CONSTANTS[14]);

    expand_sha256_schedule(&mut words, 31);
    let working = sha256_rounds(SHA256_STATE, &words, 14);
    let mut out = [0u32; 8];
    for i in 0..8 {
        out[i] = SHA256_INITIAL[i].wrapping_add(working[i]);
    }
    out
}

fn sha256_digest(data: &[u8]) -> [u8; 32] {
    debug_assert!(data.len() >= 7);
    let length = 57 + data.len();
    let pad_zeros = (55_isize - length as isize).rem_euclid(64) as usize;

    let mut padded = Vec::with_capacity(data.len() - 7 + 1 + pad_zeros + 8);
    padded.extend_from_slice(&data[7..]);
    padded.push(0x80);
    padded.resize(padded.len() + pad_zeros, 0);
    padded.extend_from_slice(&((length as u64) * 8).to_be_bytes());

    let mut state = sha256_init(&data[..7]);
    for block in padded.as_chunks::<64>().0 {
        let mut words = [0u32; 64];
        for (idx, &chunk) in block.as_chunks::<4>().0.iter().enumerate() {
            words[idx] = u32::from_be_bytes(chunk);
        }
        expand_sha256_schedule(&mut words, 16);
        let working = sha256_rounds(state, &words, 0);
        for i in 0..8 {
            state[i] = state[i].wrapping_add(working[i]);
        }
    }

    let mut digest = [0u8; 32];
    for (idx, word) in state.into_iter().enumerate() {
        digest[idx * 4..idx * 4 + 4].copy_from_slice(&word.to_be_bytes());
    }
    digest
}

fn words_le4_even(data: &[u8]) -> Vec<u32> {
    let mut padded = Vec::with_capacity(data.len() + 4);
    padded.push(0);
    padded.extend_from_slice(data);
    while padded.len() % 4 != 0 {
        padded.push(0);
    }
    let mut words: Vec<u32> = padded
        .as_chunks::<4>()
        .0
        .iter()
        .map(|&chunk| u32::from_le_bytes(chunk))
        .collect();
    if !words.len().is_multiple_of(2) {
        words.push(0);
    }
    words
}

fn cs64_digest(data: &[u8], digest: &[u8; 32]) -> (u32, u32) {
    let key_a = u32::from_le_bytes([digest[0], digest[1], digest[2], digest[3]]) | 1;
    let key_b = u32::from_le_bytes([digest[4], digest[5], digest[6], digest[7]]) | 1;
    let factors = [key_a.wrapping_mul(CS64_FACTOR), key_b.wrapping_mul(CS64_FACTOR)];

    let mut terms: Vec<u32> = CS64_COEFFICIENTS
        .iter()
        .enumerate()
        .map(|(i, &(coeff, _))| coeff.wrapping_mul(factors[i % 2]))
        .collect();
    let mut offsets: Vec<u32> = CS64_COEFFICIENTS.iter().map(|&(_, offset)| offset).collect();

    for (index, word) in words_le4_even(data).into_iter().enumerate() {
        let (key, magic) = if index % 2 == 0 {
            (key_a, 0xEF0569FB)
        } else {
            (key_b, 0xC31713DB)
        };
        let mut term = word.wrapping_mul(key);
        let mut offset = word.rotate_left(16).wrapping_mul(magic);
        if index == 0 {
            term = term.wrapping_add(CS64_ADJUSTMENT0.wrapping_mul(factors[0]));
            offset = offset.wrapping_add(CS64_ADJUSTMENT1);
        }
        terms.push(term);
        offsets.push(offset);
    }

    let (mut swap_acc, mut swap_last, mut state, mut acc) = (0u32, 0u32, 0u32, 0u32);
    for index in (0..terms.len()).step_by(2) {
        let x = terms[index];
        let y = terms[index + 1];

        let t0 = offsets[index].wrapping_add(x).rotate_left(16);
        let q0 = t0.wrapping_mul(0x76F50F34);
        swap_acc = swap_acc.wrapping_add(q0.rotate_left(16).wrapping_mul(0xC3EFEA97).wrapping_add(q0));

        let t1 = offsets[index + 1].wrapping_add(y).rotate_left(16);
        let q1 = t1.wrapping_mul(0x1881CE3C);
        swap_last = q1.rotate_left(16).wrapping_mul(0x35BD1EC9).wrapping_add(q1);
        swap_acc = swap_acc.wrapping_add(swap_last);

        state = state.wrapping_mul(key_a).wrapping_add(x);
        state = state.rotate_left(16).wrapping_mul(0xCF98B111);
        state = state.rotate_left(16).wrapping_mul(0x87085B9F);
        state = state.rotate_left(16).wrapping_mul(0x12CEB96D);
        state = state.rotate_left(16).wrapping_mul(0x257E1D83);
        acc = acc.wrapping_add(state);

        let t2 = state.wrapping_mul(key_b).wrapping_add(y);
        let t3 = t2.rotate_left(16).wrapping_mul(0xA27416F5);
        let t4 = t3.rotate_left(16).wrapping_mul(0xD38396FF);
        state = t4
            .rotate_left(16)
            .wrapping_mul(0x7C932B89)
            .rotate_left(16)
            .wrapping_mul(0xBFA49F69);
        acc = acc.wrapping_add(state);
    }

    (swap_last ^ state, swap_acc ^ acc)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn build_ssml_escapes_xml_and_formats_prosody() {
        let ssml = build_ssml("es-AR-TomasNeural", 1.2, -10, "Hola <chat> & amigos");
        assert!(ssml.contains("rate='+20%'"));
        assert!(ssml.contains("pitch='-10Hz'"));
        assert!(ssml.contains("Hola &lt;chat&gt; &amp; amigos"));
    }

    #[test]
    fn sec_ms_gec_v2_matches_expected_format_and_is_deterministic() {
        let a = generate_sec_ms_gec_v2(1_700_000_100);
        let b = generate_sec_ms_gec_v2(1_700_000_220);
        let c = generate_sec_ms_gec_v2(1_700_000_400);
        assert_eq!(a.len(), 81);
        assert_eq!(a.as_bytes()[16], b'-');
        assert!(a.split('-').all(|part| !part.is_empty()
            && part.chars().all(|ch| matches!(ch, '0'..='9' | 'A'..='F'))));
        assert_eq!(a, b);
        assert_ne!(a, c);
    }

    #[test]
    fn parse_http_date_handles_rfc2616_gmt_header() {
        assert_eq!(
            parse_http_date("Sat, 28 Nov 2026 04:01:57 GMT"),
            Some(1_795_838_517)
        );
    }

    #[test]
    fn generate_muid_is_32_uppercase_hex() {
        let muid = generate_muid();
        assert_eq!(muid.len(), 32);
        assert!(muid
            .chars()
            .all(|ch| matches!(ch, '0'..='9' | 'A'..='F')));
    }

    #[tokio::test]
    #[ignore]
    async fn live_edge_tts_synthesizes_mp3() {
        let client = EdgeTtsClient::new();
        let bytes = client
            .synthesize("es-AR-TomasNeural", 1.0, 0, "Hola chat, probando KickFlip")
            .await
            .expect("live Edge TTS synthesis failed");
        assert!(bytes.len() > 1000, "unexpectedly small mp3: {}", bytes.len());
    }
}
