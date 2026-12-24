//! Talks to any model. Three wire formats (OpenAI-compatible, Anthropic, Gemini) cover
//! every provider, and options a model rejects are dropped once and remembered, so a
//! model released tomorrow works without a code change.

use std::collections::HashMap;
use std::sync::OnceLock;
use std::time::Duration;

use anyhow::{anyhow, bail, Context, Result};
use futures_util::StreamExt;
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tokio::sync::mpsc::Sender;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Wire {
    OpenAi,
    Anthropic,
    Gemini,
}

#[derive(Debug, Clone, Serialize)]
pub struct Preset {
    pub id: &'static str,
    pub name: &'static str,
    pub wire: Wire,
    pub base: &'static str,
    pub env: &'static str,
    /// Where the user gets a key. Empty for local servers.
    pub key_url: &'static str,
    pub local: bool,
    /// Speech-to-text model on the same account, if it offers one.
    pub stt: &'static str,
}

const fn p(id: &'static str, name: &'static str, wire: Wire, base: &'static str, env: &'static str, key_url: &'static str, stt: &'static str) -> Preset {
    Preset { id, name, wire, base, env, key_url, local: key_url.is_empty(), stt }
}

pub const PRESETS: &[Preset] = &[
    p("anthropic", "Anthropic", Wire::Anthropic, "https://api.anthropic.com/v1", "ANTHROPIC_API_KEY", "https://platform.claude.com/settings/keys", ""),
    p("openai", "OpenAI", Wire::OpenAi, "https://api.openai.com/v1", "OPENAI_API_KEY", "https://platform.openai.com/api-keys", "gpt-4o-mini-transcribe"),
    p("google", "Google Gemini", Wire::Gemini, "https://generativelanguage.googleapis.com/v1beta", "GEMINI_API_KEY", "https://aistudio.google.com/apikey", "gemini-flash-latest"),
    p("groq", "Groq", Wire::OpenAi, "https://api.groq.com/openai/v1", "GROQ_API_KEY", "https://console.groq.com/keys", "whisper-large-v3-turbo"),
    p("openrouter", "OpenRouter", Wire::OpenAi, "https://openrouter.ai/api/v1", "OPENROUTER_API_KEY", "https://openrouter.ai/keys", ""),
    p("cerebras", "Cerebras", Wire::OpenAi, "https://api.cerebras.ai/v1", "CEREBRAS_API_KEY", "https://cloud.cerebras.ai", ""),
    p("xai", "xAI", Wire::OpenAi, "https://api.x.ai/v1", "XAI_API_KEY", "https://console.x.ai", ""),
    p("mistral", "Mistral", Wire::OpenAi, "https://api.mistral.ai/v1", "MISTRAL_API_KEY", "https://console.mistral.ai/api-keys", "voxtral-mini-latest"),
    p("deepseek", "DeepSeek", Wire::OpenAi, "https://api.deepseek.com/v1", "DEEPSEEK_API_KEY", "https://platform.deepseek.com/api_keys", ""),
    p("ollama", "Ollama", Wire::OpenAi, "http://127.0.0.1:11434/v1", "", "", ""),
    p("lmstudio", "LM Studio", Wire::OpenAi, "http://127.0.0.1:1234/v1", "", "", ""),
    p("custom", "Custom endpoint", Wire::OpenAi, "", "", "", ""),
];

pub fn preset(id: &str) -> Option<&'static Preset> {
    PRESETS.iter().find(|p| p.id == id)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Effort {
    #[default]
    Instant,
    Balanced,
    Deep,
}

impl Effort {
    pub fn harder(self) -> Self {
        match self {
            Effort::Instant => Effort::Balanced,
            _ => Effort::Deep,
        }
    }
}

#[derive(Clone, Debug)]
pub struct Model {
    pub provider: String,
    pub wire: Wire,
    pub base: String,
    pub key: String,
    pub name: String,
}

impl Model {
    /// Gemini and Qwen are trained to point on a 0-1000 grid; the rest use image pixels.
    pub fn grid(&self) -> bool {
        let n = self.name.to_lowercase();
        self.wire == Wire::Gemini || n.contains("gemini") || n.contains("qwen")
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    User,
    Assistant,
}

#[derive(Debug, Clone)]
pub struct Msg {
    pub role: Role,
    pub text: String,
    /// Base64 JPEG.
    pub image: Option<String>,
}

pub fn http() -> &'static reqwest::Client {
    static C: OnceLock<reqwest::Client> = OnceLock::new();
    C.get_or_init(|| {
        reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(8))
            .read_timeout(Duration::from_secs(90))
            .pool_idle_timeout(Duration::from_secs(300))
            .tcp_nodelay(true)
            .user_agent("skyshot")
            .build()
            .expect("http client")
    })
}

/// Opens the TLS connection early, so the first token isn't waiting on a handshake.
pub async fn prewarm(base: &str) {
    if !base.is_empty() {
        let _ = http().head(base).timeout(Duration::from_secs(5)).send().await;
    }
}

/// What we've learned about a model: which reasoning option it accepts and what it rejects.
#[derive(Clone, Copy, Default)]
struct Quirks {
    effort_idx: usize,
    old_max_tokens: bool,
    no_images: bool,
}

fn quirks() -> &'static Mutex<HashMap<String, Quirks>> {
    static Q: OnceLock<Mutex<HashMap<String, Quirks>>> = OnceLock::new();
    Q.get_or_init(Default::default)
}

/// Reasoning settings to try, best first. Past the end of the list, none is sent.
fn effort_options(wire: Wire, e: Effort) -> Vec<Value> {
    match wire {
        Wire::OpenAi => match e {
            Effort::Instant => vec![json!("none"), json!("minimal"), json!("low")],
            Effort::Balanced => vec![json!("low")],
            Effort::Deep => vec![json!("high"), json!("medium")],
        },
        Wire::Anthropic => vec![json!(match e {
            Effort::Instant => "low",
            Effort::Balanced => "medium",
            Effort::Deep => "high",
        })],
        Wire::Gemini => match e {
            Effort::Instant => vec![json!({"thinkingLevel": "minimal"}), json!({"thinkingLevel": "low"}), json!({"thinkingBudget": 0})],
            Effort::Balanced => vec![json!({"thinkingLevel": "low"}), json!({"thinkingBudget": 1024})],
            Effort::Deep => vec![json!({"thinkingLevel": "high"}), json!({"thinkingBudget": 8192})],
        },
    }
}

fn body(m: &Model, system: &str, msgs: &[Msg], effort: Option<&Value>, q: Quirks) -> Value {
    let image = |msg: &Msg| if q.no_images { None } else { msg.image.clone() };
    match m.wire {
        Wire::OpenAi => {
            let mut list = vec![json!({"role": "system", "content": system})];
            for msg in msgs {
                let role = if msg.role == Role::User { "user" } else { "assistant" };
                list.push(match image(msg) {
                    Some(b64) => json!({"role": role, "content": [
                        {"type": "text", "text": msg.text},
                        {"type": "image_url", "image_url": {"url": format!("data:image/jpeg;base64,{b64}")}},
                    ]}),
                    None => json!({"role": role, "content": msg.text}),
                });
            }
            let mut b = json!({"model": m.name, "messages": list, "stream": true});
            b[if q.old_max_tokens { "max_tokens" } else { "max_completion_tokens" }] = json!(8192);
            if let Some(e) = effort {
                b["reasoning_effort"] = e.clone();
            }
            b
        }
        Wire::Anthropic => {
            let list: Vec<Value> = msgs
                .iter()
                .map(|msg| {
                    let role = if msg.role == Role::User { "user" } else { "assistant" };
                    let mut c = Vec::new();
                    if let Some(b64) = image(msg) {
                        c.push(json!({"type": "image", "source": {"type": "base64", "media_type": "image/jpeg", "data": b64}}));
                    }
                    c.push(json!({"type": "text", "text": msg.text}));
                    json!({"role": role, "content": c})
                })
                .collect();
            let mut b = json!({"model": m.name, "system": system, "messages": list, "stream": true, "max_tokens": 16000});
            if let Some(e) = effort {
                b["output_config"] = json!({"effort": e});
            }
            b
        }
        Wire::Gemini => {
            let list: Vec<Value> = msgs
                .iter()
                .map(|msg| {
                    let role = if msg.role == Role::User { "user" } else { "model" };
                    let mut c = Vec::new();
                    if let Some(b64) = image(msg) {
                        c.push(json!({"inlineData": {"mimeType": "image/jpeg", "data": b64}}));
                    }
                    c.push(json!({"text": msg.text}));
                    json!({"role": role, "parts": c})
                })
                .collect();
            let mut b = json!({
                "systemInstruction": {"parts": [{"text": system}]},
                "contents": list,
                "generationConfig": {"maxOutputTokens": 8192},
            });
            if let Some(e) = effort {
                b["generationConfig"]["thinkingConfig"] = e.clone();
            }
            b
        }
    }
}

fn auth(req: reqwest::RequestBuilder, m: &Model) -> reqwest::RequestBuilder {
    match m.wire {
        Wire::OpenAi if m.key.is_empty() => req,
        Wire::OpenAi => req.bearer_auth(&m.key),
        Wire::Anthropic => req.header("x-api-key", &m.key).header("anthropic-version", "2023-06-01"),
        Wire::Gemini => req.header("x-goog-api-key", &m.key),
    }
}

/// Pulls the human-readable part out of a provider's error body.
fn error_text(raw: &str) -> String {
    let v: Value = serde_json::from_str(raw).unwrap_or(Value::Null);
    let v = if v.is_array() { v[0].clone() } else { v };
    let msg = v["error"]["message"].as_str().or(v["error"].as_str()).or(v["message"].as_str()).unwrap_or(raw);
    msg.chars().take(300).collect()
}

fn explain(status: u16, raw: &str, m: &Model) -> anyhow::Error {
    let name = preset(&m.provider).map_or("The provider", |p| p.name);
    let detail = error_text(raw);
    match status {
        401 | 403 => anyhow!("{name} rejected the API key. Check it in Settings. ({detail})"),
        404 => anyhow!("{name} doesn't have a model called \"{}\". Pick another one. ({detail})", m.name),
        429 => anyhow!("{name} says you've hit a rate or credit limit. ({detail})"),
        _ => anyhow!("{name} returned an error ({status}): {detail}"),
    }
}

/// Streams the reply's text into `tx`. Dropping the receiver cancels the request.
pub async fn stream(m: &Model, system: &str, msgs: &[Msg], effort: Effort, tx: Sender<String>) -> Result<()> {
    let options = effort_options(m.wire, effort);
    let qkey = format!("{}|{}|{:?}", m.provider, m.name, effort);
    let mut q = quirks().lock().get(&qkey).copied().unwrap_or_default();
    let url = match m.wire {
        Wire::OpenAi => format!("{}/chat/completions", m.base),
        Wire::Anthropic => format!("{}/messages", m.base),
        Wire::Gemini => format!("{}/models/{}:streamGenerateContent?alt=sse", m.base, m.name),
    };

    let mut transient = 0;
    let resp = loop {
        let req = auth(http().post(&url), m).json(&body(m, system, msgs, options.get(q.effort_idx), q));
        let resp = match req.send().await {
            Ok(r) => r,
            Err(e) if e.is_connect() && preset(&m.provider).is_some_and(|p| p.local) => {
                bail!("Nothing is answering at {}. Is the local model server running?", m.base)
            }
            Err(e) => return Err(e).context("Couldn't reach the model"),
        };
        let status = resp.status().as_u16();
        if resp.status().is_success() {
            break resp;
        }
        let raw = resp.text().await.unwrap_or_default();
        if matches!(status, 500 | 502 | 503 | 529) && transient < 2 {
            transient += 1;
            tokio::time::sleep(Duration::from_millis(400 * transient)).await;
            continue;
        }
        if !matches!(status, 400 | 404 | 415 | 422) {
            return Err(explain(status, &raw, m));
        }
        let low = raw.to_lowercase();
        if low.contains("max_completion_tokens") && !q.old_max_tokens {
            q.old_max_tokens = true;
        } else if (low.contains("image") || low.contains("multimodal") || low.contains("vision"))
            && !q.no_images
            && msgs.iter().any(|m| m.image.is_some())
        {
            q.no_images = true;
        } else if status != 404 && q.effort_idx < options.len() {
            q.effort_idx += 1;
        } else {
            return Err(explain(status, &raw, m));
        }
    };
    quirks().lock().insert(qkey, q);

    let mut bytes = resp.bytes_stream();
    let mut buf: Vec<u8> = Vec::new();
    while let Some(chunk) = bytes.next().await {
        buf.extend_from_slice(&chunk.context("The model's reply was cut off")?);
        while let Some(i) = buf.iter().position(|b| *b == b'\n') {
            let line: Vec<u8> = buf.drain(..=i).collect();
            let line = String::from_utf8_lossy(&line);
            let Some(data) = line.trim().strip_prefix("data:") else { continue };
            let Ok(v) = serde_json::from_str::<Value>(data.trim()) else { continue };
            if let Some(text) = delta(m, &v)? {
                if !text.is_empty() && tx.send(text).await.is_err() {
                    return Ok(());
                }
            }
        }
    }
    Ok(())
}

fn delta(m: &Model, v: &Value) -> Result<Option<String>> {
    if !v["error"].is_null() {
        bail!("{}", error_text(&v.to_string()));
    }
    Ok(match m.wire {
        Wire::OpenAi => v["choices"][0]["delta"]["content"].as_str().map(String::from),
        Wire::Anthropic => {
            if v["delta"]["stop_reason"] == "refusal" {
                bail!("The model declined this request.");
            }
            v["delta"]["text"].as_str().map(String::from)
        }
        Wire::Gemini => {
            if let Some(r) = v["promptFeedback"]["blockReason"].as_str() {
                bail!("The model declined this request ({r}).");
            }
            v["candidates"][0]["content"]["parts"].as_array().map(|parts| {
                parts.iter().filter(|p| p["thought"] != true).filter_map(|p| p["text"].as_str()).collect()
            })
        }
    })
}

/// The provider's live model list, so the picker is never out of date.
pub async fn list_models(m: &Model) -> Result<Vec<String>> {
    let url = match m.wire {
        Wire::OpenAi => format!("{}/models", m.base),
        Wire::Anthropic => format!("{}/models?limit=100", m.base),
        Wire::Gemini => format!("{}/models?pageSize=200", m.base),
    };
    let resp = auth(http().get(url), m)
        .timeout(Duration::from_secs(12))
        .send()
        .await
        .map_err(|_| anyhow!("Couldn't reach {}", m.base))?;
    let status = resp.status();
    let raw = resp.text().await?;
    if !status.is_success() {
        return Err(explain(status.as_u16(), &raw, m));
    }
    let v: Value = serde_json::from_str(&raw).context("Unexpected reply from the provider")?;
    let mut out: Vec<String> = match m.wire {
        Wire::Gemini => v["models"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|m| m["supportedGenerationMethods"].as_array().is_some_and(|a| a.iter().any(|x| x == "generateContent")))
            .filter_map(|m| m["name"].as_str())
            .map(|n| n.trim_start_matches("models/").to_string())
            .collect(),
        _ => v["data"].as_array().into_iter().flatten().filter_map(|m| m["id"].as_str()).map(String::from).collect(),
    };
    const NOT_CHAT: &[&str] = &["embed", "whisper", "tts", "dall-e", "moderation", "transcribe", "image", "imagen", "veo", "sora", "audio", "realtime", "guard", "rerank", "aqa"];
    out.retain(|n| !NOT_CHAT.iter().any(|x| n.to_lowercase().contains(x)));
    if m.wire != Wire::Anthropic {
        out.sort();
    }
    out.dedup();
    Ok(out)
}

/// Speech to text. `m.name` is the transcription model.
pub async fn transcribe(m: &Model, wav: Vec<u8>) -> Result<String> {
    let resp = match m.wire {
        Wire::OpenAi => {
            let part = reqwest::multipart::Part::bytes(wav).file_name("speech.wav").mime_str("audio/wav")?;
            let form = reqwest::multipart::Form::new().text("model", m.name.clone()).part("file", part);
            auth(http().post(format!("{}/audio/transcriptions", m.base)), m).multipart(form)
        }
        Wire::Gemini => {
            use base64::{engine::general_purpose::STANDARD, Engine};
            auth(http().post(format!("{}/models/{}:generateContent", m.base, m.name)), m).json(&json!({
                "contents": [{"role": "user", "parts": [
                    {"text": "Transcribe this speech exactly, in the language spoken. Reply with only the words. If there is no speech, reply with nothing."},
                    {"inlineData": {"mimeType": "audio/wav", "data": STANDARD.encode(wav)}},
                ]}],
            }))
        }
        Wire::Anthropic => bail!("This provider has no speech-to-text"),
    }
    .timeout(Duration::from_secs(20))
    .send()
    .await
    .context("Couldn't reach the speech service")?;
    let status = resp.status();
    let raw = resp.text().await?;
    if !status.is_success() {
        return Err(explain(status.as_u16(), &raw, m));
    }
    let v: Value = serde_json::from_str(&raw)?;
    let text = match m.wire {
        Wire::Gemini => v["candidates"][0]["content"]["parts"].as_array().into_iter().flatten().filter_map(|p| p["text"].as_str()).collect(),
        _ => v["text"].as_str().unwrap_or("").to_string(),
    };
    Ok(text.trim().to_string())
}
