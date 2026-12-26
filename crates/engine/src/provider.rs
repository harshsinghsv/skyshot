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
    /// Gemini, GLM and Qwen are trained to point on a 0-1000 grid; the rest use image
    /// pixels, and so did Qwen before version 3.
    pub fn grid(&self) -> bool {
        let n = self.name.to_lowercase();
        self.wire == Wire::Gemini || n.contains("gemini") || n.contains("glm") || n.contains("qwen") && !n.contains("qwen2")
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

/// This computer or the local network, which a system proxy usually can't reach.
pub fn is_local(url: &str) -> bool {
    let host = url.split("://").nth(1).unwrap_or(url).split('/').next().unwrap_or("");
    if host.starts_with("[::1]") {
        return true;
    }
    let host = host.split(':').next().unwrap_or("").to_lowercase();
    match host.parse::<std::net::Ipv4Addr>() {
        Ok(ip) => ip.is_loopback() || ip.is_private() || (ip.octets()[0] == 100 && ip.octets()[1] & 0xC0 == 64),
        Err(_) => host == "localhost" || host.ends_with(".local"),
    }
}

pub fn http(url: &str) -> &'static reqwest::Client {
    static NEAR: OnceLock<reqwest::Client> = OnceLock::new();
    static FAR: OnceLock<reqwest::Client> = OnceLock::new();
    let near = is_local(url);
    (if near { &NEAR } else { &FAR }).get_or_init(|| {
        let b = reqwest::Client::builder();
        if near { b.no_proxy() } else { b }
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
        let _ = http(base).head(base).timeout(Duration::from_secs(5)).send().await;
    }
}

/// What we've learned about a model: which reasoning option it accepts and what it rejects.
#[derive(Clone, Copy, Default)]
struct Quirks {
    effort_idx: usize,
    old_max_tokens: bool,
    no_images: bool,
    no_max: bool,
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
            if !q.no_max {
                b[if q.old_max_tokens { "max_tokens" } else { "max_completion_tokens" }] = json!(8192);
            }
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
    'attempt: loop {
        let resp = loop {
            let req = auth(http(&url).post(&url), m).json(&body(m, system, msgs, options.get(q.effort_idx), q));
            let resp = match req.send().await {
                Ok(r) => r,
                Err(e) if e.is_connect() && is_local(&m.base) => {
                    bail!("Nothing is answering at {}. Is the local model server running?", m.base)
                }
                Err(e) if !e.is_timeout() && transient < 2 => {
                    transient += 1;
                    tokio::time::sleep(Duration::from_millis(300 * transient)).await;
                    continue;
                }
                Err(e) => return Err(e).context("Couldn't reach the model. Check your internet connection"),
            };
            let status = resp.status().as_u16();
            if resp.status().is_success() {
                break resp;
            }
            let wait = resp.headers().get("retry-after").and_then(|v| v.to_str().ok()?.parse::<u64>().ok());
            let raw = resp.text().await.unwrap_or_default();
            // A short queue is worth waiting out. A long one is worth telling the user about.
            if let (429, Some(s @ 0..=8), true) = (status, wait, transient < 2) {
                transient += 1;
                tokio::time::sleep(Duration::from_millis(s * 1000 + 200)).await;
                continue;
            }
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
            } else if m.wire == Wire::OpenAi && !q.no_max && ["max_tokens", "output tokens", "context length"].iter().any(|w| low.contains(w)) {
                q.no_max = true;
            // Groq's text-only models never mention the image, only that the content isn't plain text.
            } else if ["image", "multimodal", "vision", "content must be a string"].iter().any(|w| low.contains(w))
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
        quirks().lock().insert(qkey.clone(), q);

        let mut bytes = resp.bytes_stream();
        let mut buf: Vec<u8> = Vec::new();
        let (mut sent, mut full) = (false, false);
        while let Some(chunk) = bytes.next().await {
            match chunk {
                Ok(c) => buf.extend_from_slice(&c),
                // Nothing has been acted on yet, so asking again is safe.
                Err(_) if !sent && transient < 2 => {
                    transient += 1;
                    continue 'attempt;
                }
                Err(e) => return Err(e).context("The model's reply was cut off"),
            }
            while let Some(i) = buf.iter().position(|b| *b == b'\n') {
                let line: Vec<u8> = buf.drain(..=i).collect();
                let line = String::from_utf8_lossy(&line);
                let Some(data) = line.trim().strip_prefix("data:") else { continue };
                let Ok(v) = serde_json::from_str::<Value>(data.trim()) else { continue };
                full |= out_of_room(m.wire, &v);
                if let Some(text) = delta(m, &v)? {
                    sent |= !text.is_empty();
                    if !text.is_empty() && tx.send(text).await.is_err() {
                        return Ok(());
                    }
                }
            }
        }
        if full && !sent {
            bail!("{} spent its whole reply thinking and never got to act. Try the Instant setting or another model.", m.name);
        }
        return Ok(());
    }
}

/// The reply ended because it hit the length limit.
fn out_of_room(wire: Wire, v: &Value) -> bool {
    match wire {
        Wire::OpenAi => v["choices"][0]["finish_reason"] == "length",
        Wire::Anthropic => v["delta"]["stop_reason"] == "max_tokens",
        Wire::Gemini => v["candidates"][0]["finishReason"] == "MAX_TOKENS",
    }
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
    let resp = auth(http(&url).get(&url), m)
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
    const NOT_CHAT: &[&str] = &["embed", "whisper", "tts", "dall-e", "moderation", "transcribe", "image", "imagen", "veo", "sora", "audio", "realtime", "guard", "rerank", "aqa", "orpheus"];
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
            auth(http(&m.base).post(format!("{}/audio/transcriptions", m.base)), m).multipart(form)
        }
        Wire::Gemini => {
            use base64::{engine::general_purpose::STANDARD, Engine};
            auth(http(&m.base).post(format!("{}/models/{}:generateContent", m.base, m.name)), m).json(&json!({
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

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    const HELLO: &str = "data: {\"choices\":[{\"delta\":{\"content\":\"hello\"}}]}\n\n";

    fn reply(status: &str, extra: &str, body: &str) -> String {
        format!("HTTP/1.1 {status}\r\ncontent-length: {}\r\n{extra}connection: close\r\n\r\n{body}", body.len())
    }

    /// Serves `replies` in order, one per connection. Returns the text and the requests seen.
    async fn talk(name: &str, replies: Vec<String>) -> (Result<String>, Vec<String>) {
        talk_with(name, None, replies).await
    }

    async fn talk_with(name: &str, image: Option<&str>, replies: Vec<String>) -> (Result<String>, Vec<String>) {
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}/v1", l.local_addr().unwrap());
        let server = tokio::spawn(async move {
            let mut seen = Vec::new();
            for r in replies {
                let (mut s, _) = l.accept().await.unwrap();
                let mut buf = Vec::new();
                let mut tmp = [0; 4096];
                loop {
                    let n = s.read(&mut tmp).await.unwrap();
                    buf.extend_from_slice(&tmp[..n]);
                    let text = String::from_utf8_lossy(&buf).to_string();
                    let Some((head, body)) = text.split_once("\r\n\r\n") else { continue };
                    let want = head.to_lowercase().lines().find_map(|l| l.strip_prefix("content-length: ")?.parse().ok()).unwrap_or(0);
                    if n == 0 || body.len() >= want {
                        seen.push(body.to_string());
                        break;
                    }
                }
                s.write_all(r.as_bytes()).await.unwrap();
            }
            seen
        });
        let m = Model { provider: "custom".into(), wire: Wire::OpenAi, base, key: String::new(), name: name.into() };
        let (tx, mut rx) = tokio::sync::mpsc::channel(64);
        let msg = [Msg { role: Role::User, text: "hi".into(), image: image.map(String::from) }];
        let r = stream(&m, "s", &msg, Effort::Instant, tx).await;
        let mut out = String::new();
        while let Some(t) = rx.recv().await {
            out.push_str(&t);
        }
        (r.map(|_| out), server.await.unwrap())
    }

    #[tokio::test]
    async fn asks_again_when_the_connection_drops_before_any_words() {
        let dropped = "HTTP/1.1 200 OK\r\ncontent-length: 500\r\n\r\n: hold on\n\n".to_string();
        let (r, seen) = talk("t-drop", vec![dropped, reply("200 OK", "", HELLO)]).await;
        assert_eq!((r.unwrap().as_str(), seen.len()), ("hello", 2));
    }

    #[tokio::test]
    async fn never_repeats_a_reply_that_had_started() {
        let half = format!("HTTP/1.1 200 OK\r\ncontent-length: 500\r\n\r\n{HELLO}");
        let (r, seen) = talk("t-half", vec![half]).await;
        assert!(r.is_err());
        assert_eq!(seen.len(), 1);
    }

    #[tokio::test]
    async fn waits_out_a_short_queue_but_reports_a_long_one() {
        let busy = |s: &str| reply("429 Too Many Requests", &format!("retry-after: {s}\r\n"), "{\"error\":\"slow down\"}");
        assert_eq!(talk("t-429", vec![busy("0"), reply("200 OK", "", HELLO)]).await.0.unwrap(), "hello");
        assert!(talk("t-429b", vec![busy("3600")]).await.0.unwrap_err().to_string().contains("slow down"));
    }

    #[tokio::test]
    async fn drops_a_length_limit_the_model_rejects() {
        let no = reply("400 Bad Request", "", "{\"error\":{\"message\":\"max_tokens is too large: 8192\"}}");
        let (r, seen) = talk("t-max", vec![no, reply("200 OK", "", HELLO)]).await;
        assert_eq!(r.unwrap(), "hello");
        assert!(seen[0].contains("8192") && !seen[1].contains("8192"));
    }

    #[tokio::test]
    async fn drops_the_screenshot_for_a_text_only_model() {
        let no = reply("400 Bad Request", "", "{\"error\":{\"message\":\"'messages.1' : for 'role:user' the following must be satisfied[('messages[1].content' : messages[1].content must be a string)]\"}}");
        let (r, seen) = talk_with("t-text-only", Some("AAAA"), vec![no, reply("200 OK", "", HELLO)]).await;
        assert_eq!(r.unwrap(), "hello");
        assert!(seen[0].contains("image_url") && !seen[1].contains("image_url"));
    }

    #[tokio::test]
    async fn says_so_when_thinking_used_up_the_reply() {
        let b = "data: {\"choices\":[{\"delta\":{},\"finish_reason\":\"length\"}]}\n\n";
        let e = talk("t-think", vec![reply("200 OK", "", b)]).await.0.unwrap_err().to_string();
        assert!(e.contains("thinking"), "{e}");
    }

    #[test]
    fn knows_which_servers_are_nearby() {
        for u in ["http://localhost:1/v1", "http://127.0.0.1", "http://192.168.0.4:80", "http://100.90.1.2/v1", "http://[::1]:5/v1"] {
            assert!(is_local(u), "{u}");
        }
        for u in ["https://api.openai.com/v1", "https://100.200.1.1", "https://localhost.example.com"] {
            assert!(!is_local(u), "{u}");
        }
    }
}
