//! Talks to any model. Three wire formats (OpenAI-compatible, Anthropic, Gemini) cover
//! every provider, and options a model rejects are dropped once and remembered, so a
//! model released tomorrow works without a code change.

use std::collections::HashMap;
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use anyhow::{anyhow, bail, Context, Result};
use futures_util::StreamExt;
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tokio::sync::mpsc::Sender;

use crate::chatgpt;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Wire {
    OpenAi,
    Anthropic,
    Gemini,
    /// OpenAI's newer format, the only one a ChatGPT plan works with.
    Responses,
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
    /// The user signs in instead of pasting a key.
    pub sign_in: bool,
    /// Speech-to-text model on the same account, if it offers one.
    pub stt: &'static str,
}

const fn p(id: &'static str, name: &'static str, wire: Wire, base: &'static str, env: &'static str, key_url: &'static str, stt: &'static str) -> Preset {
    Preset { id, name, wire, base, env, key_url, local: key_url.is_empty(), sign_in: false, stt }
}

pub const PRESETS: &[Preset] = &[
    Preset { sign_in: true, ..p(chatgpt::ID, "ChatGPT", Wire::Responses, "https://api.openai.com/v1", "", "https://chatgpt.com/settings/usage", "") },
    p("anthropic", "Anthropic", Wire::Anthropic, "https://api.anthropic.com/v1", "ANTHROPIC_API_KEY", "https://platform.claude.com/settings/keys", ""),
    p("openai", "OpenAI", Wire::OpenAi, "https://api.openai.com/v1", "OPENAI_API_KEY", "https://platform.openai.com/api-keys", "gpt-4o-mini-transcribe"),
    p("google", "Google Gemini", Wire::Gemini, "https://generativelanguage.googleapis.com/v1beta", "GEMINI_API_KEY", "https://aistudio.google.com/apikey", "gemini-flash-latest"),
    p("nvidia", "NVIDIA", Wire::OpenAi, "https://integrate.api.nvidia.com/v1", "NVIDIA_API_KEY", "https://build.nvidia.com/settings/api-keys", "nvidia/nemotron-3-nano-omni-30b-a3b-reasoning"),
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

/// Free models that can stand in for each other on the same key while one is overrun, best first.
/// NVIDIA's are shared by everyone, and at times one refuses every request for minutes. Smaller
/// ones were quicker to get, but in tests they applied for the wrong job and closed the browser.
const STAND_INS: &[(&str, &[&str])] = &[(
    "nvidia",
    &["nvidia/nemotron-3.5-super-vl-120b-a12b", "thinkingmachines/inkling-2-mini"],
)];

/// The chosen model, and then the ones that can stand in for it.
pub fn with_stand_ins(m: &Model) -> Vec<Model> {
    let others = STAND_INS.iter().filter(|(p, _)| *p == m.provider && m.base.contains("nvidia.com")).flat_map(|(_, names)| names.iter());
    let others = others.filter(|n| **n != m.name).map(|n| Model { name: n.to_string(), ..m.clone() });
    std::iter::once(m.clone()).chain(others).collect()
}

/// The model to suggest for a provider. NVIDIA's did best in SkyShot's own test, `examples/models.rs`:
/// quick, and right. DeepSeek's hasn't been through it yet, but is the one its maker trained to use a computer.
pub const SUGGESTED: &[(&str, &str)] = &[("nvidia", "thinkingmachines/inkling-2-mini"), ("deepseek", "deepseek-flash")];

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

const CONNECT: Duration = Duration::from_millis(2500);

/// True when nothing was sent yet, so asking again can't do anything twice.
fn never_left(e: &anyhow::Error) -> bool {
    e.downcast_ref::<reqwest::Error>().is_some_and(|e| e.is_connect())
}

pub fn http(url: &str) -> &'static reqwest::Client {
    static NEAR: OnceLock<reqwest::Client> = OnceLock::new();
    static FAR: OnceLock<reqwest::Client> = OnceLock::new();
    let near = is_local(url);
    (if near { &NEAR } else { &FAR }).get_or_init(|| {
        let b = reqwest::Client::builder();
        if near { b.no_proxy() } else { b }
            // Opening a connection takes a fraction of a second or, when a packet is lost on
            // the way, for ever. Starting over is quicker than waiting.
            .connect_timeout(CONNECT)
            // Mobile and home networks drop quiet connections without a word. Asking now and then
            // keeps ours open, and shows at once when it's gone.
            .tcp_keepalive(Duration::from_secs(15))
            .http2_keep_alive_interval(Duration::from_secs(10))
            .http2_keep_alive_timeout(Duration::from_secs(3))
            .http2_keep_alive_while_idle(true)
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

/// Gets everything ready for the first request to this model.
pub async fn prepare(m: &Model) {
    let _ = tokio::join!(prewarm(&m.base), pass(m, None));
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
fn effort_options(wire: Wire, model: &str, e: Effort) -> Vec<Value> {
    match wire {
        // Told not to think, Inkling thinks for longer than when told to think a little.
        Wire::OpenAi if e == Effort::Instant && model.contains("inkling") => vec![json!("low"), json!("minimal")],
        Wire::OpenAi | Wire::Responses => match e {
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
    let words = |msg: &Msg| match &msg.image {
        Some(_) if q.no_images => format!("{}\n(The image couldn't be sent, and asking for one won't help. Go by the list.)", msg.text),
        _ => msg.text.clone(),
    };
    match m.wire {
        Wire::OpenAi => {
            let mut list = vec![json!({"role": "system", "content": system})];
            for msg in msgs {
                let role = if msg.role == Role::User { "user" } else { "assistant" };
                list.push(match image(msg) {
                    Some(b64) => json!({"role": role, "content": [
                        {"type": "text", "text": words(msg)},
                        {"type": "image_url", "image_url": {"url": format!("data:image/jpeg;base64,{b64}")}},
                    ]}),
                    None => json!({"role": role, "content": words(msg)}),
                });
            }
            let mut b = json!({"model": m.name, "messages": list, "stream": true});
            if !q.no_max {
                b[if q.old_max_tokens || m.provider == "deepseek" { "max_tokens" } else { "max_completion_tokens" }] = json!(8192);
            }
            if let Some(e) = effort {
                b["reasoning_effort"] = e.clone();
            }
            b
        }
        Wire::Responses => {
            let list: Vec<Value> = msgs
                .iter()
                .map(|msg| {
                    let (role, kind) = if msg.role == Role::User { ("user", "input_text") } else { ("assistant", "output_text") };
                    let mut c = vec![json!({"type": kind, "text": words(msg)})];
                    if let Some(b64) = image(msg) {
                        c.push(json!({"type": "input_image", "image_url": format!("data:image/jpeg;base64,{b64}")}));
                    }
                    json!({"role": role, "content": c})
                })
                .collect();
            let mut b = json!({"model": m.name, "instructions": system, "input": list, "stream": true, "store": false});
            if let Some(e) = effort {
                b["reasoning"] = json!({"effort": e});
            }
            b
        }
        Wire::Anthropic => {
            let mut list: Vec<Value> = msgs
                .iter()
                .map(|msg| {
                    let role = if msg.role == Role::User { "user" } else { "assistant" };
                    let mut c = Vec::new();
                    if let Some(b64) = image(msg) {
                        c.push(json!({"type": "image", "source": {"type": "base64", "media_type": "image/jpeg", "data": b64}}));
                    }
                    c.push(json!({"type": "text", "text": words(msg)}));
                    json!({"role": role, "content": c})
                })
                .collect();
            // What it has read before can come from a cache: the rules, and the conversation up to
            // the newest message. Not that one, because its screen is cut out on the next turn.
            let keep = json!({"type": "ephemeral"});
            if let Some(settled) = list.iter_mut().rev().nth(1).and_then(|l| l["content"].as_array_mut()).and_then(|c| c.last_mut()) {
                settled["cache_control"] = keep.clone();
            }
            let system = json!([{"type": "text", "text": system, "cache_control": keep}]);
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
                    c.push(json!({"text": words(msg)}));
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
        Wire::OpenAi | Wire::Responses => req.bearer_auth(&m.key),
        Wire::Anthropic => req.header("x-api-key", &m.key).header("anthropic-version", "2023-06-01"),
        Wire::Gemini => req.header("x-goog-api-key", &m.key),
    }
}

/// Pulls the human-readable part out of a provider's error body.
fn error_text(raw: &str) -> String {
    let v: Value = serde_json::from_str(raw).unwrap_or(Value::Null);
    let v = if v.is_array() { v[0].clone() } else { v };
    let msg = v["error"]["message"].as_str().or(v["error"].as_str()).or(v["message"].as_str()).or(v["detail"].as_str()).unwrap_or(raw);
    msg.chars().take(300).collect()
}

fn explain(status: u16, raw: &str, m: &Model) -> anyhow::Error {
    let name = preset(&m.provider).map_or("The provider", |p| p.name);
    let detail = error_text(raw);
    if m.provider == chatgpt::ID {
        let code = serde_json::from_str::<Value>(raw).ok().and_then(|v| v["error"]["code"].as_str().map(String::from)).unwrap_or_default();
        return plan_trouble(status, &code, &detail);
    }
    match status {
        401 | 403 => anyhow!("{name} rejected the API key. Check it in Settings. ({detail})"),
        404 => anyhow!("{name} doesn't have a model called \"{}\". Pick another one. ({detail})", m.name),
        429 => anyhow!("{name} says you've hit a rate or credit limit. ({detail})"),
        _ => anyhow!("{name} returned an error ({status}): {detail}"),
    }
}

/// Why a ChatGPT plan can't be used right now, in words that say what to do about it.
fn plan_trouble(status: u16, code: &str, detail: &str) -> anyhow::Error {
    match (status, code.strip_prefix("subscription_sharing_").unwrap_or(code)) {
        (_, "usage_limit_exceeded") => anyhow!("Your ChatGPT plan has reached its usage limit for now. See it under ChatGPT in Settings, or pick another model."),
        (_, "user_not_eligible") => anyhow!("This ChatGPT account can't be used in other apps. Pick another model in Settings. ({detail})"),
        (_, "usage_unavailable" | "user_unavailable") => anyhow!("ChatGPT returned an error (503): {detail}"),
        (401, _) => anyhow!("{}", chatgpt::SIGNED_OUT),
        (403, _) => anyhow!("ChatGPT didn't allow this. ({detail})"),
        (429, _) => anyhow!("ChatGPT says you've hit a rate or credit limit. ({detail})"),
        (0, _) => anyhow!("{detail}"),
        _ => anyhow!("ChatGPT returned an error ({status}): {detail}"),
    }
}

/// How long to leave pictures out after a service failed on one. Doubles while it keeps failing.
const PICTURE_REST: Duration = Duration::from_secs(20);
const LONGEST_REST: Duration = Duration::from_secs(300);

/// How long to go easy on a service after it said there were too many requests.
const CROWDED: Duration = Duration::from_secs(60);

fn crowded() -> &'static Mutex<Option<Instant>> {
    static T: OnceLock<Mutex<Option<Instant>>> = OnceLock::new();
    T.get_or_init(Default::default)
}

/// Models that failed on a picture they could do without: since when, and for how long to rest.
fn picture_trouble() -> &'static Mutex<HashMap<String, (Instant, Duration)>> {
    static T: OnceLock<Mutex<HashMap<String, (Instant, Duration)>>> = OnceLock::new();
    T.get_or_init(Default::default)
}

/// Whether it's worth sending this model a picture right now.
pub fn sees(m: &Model) -> bool {
    let id = format!("{}|{}", m.provider, m.name);
    let text_only = quirks().lock().iter().any(|(k, q)| q.no_images && k.strip_prefix(&id).is_some_and(|r| r.starts_with('|')));
    // DeepSeek documents this one as text only, so there's no need to find out by failing.
    let text_only = text_only || m.name == "deepseek-v4-pro";
    !text_only && picture_trouble().lock().get(&id).is_none_or(|(since, rest)| since.elapsed() >= *rest)
}

/// Whether this kind of failure tends to be over in a few seconds.
pub fn passing(e: &anyhow::Error) -> bool {
    let t = e.to_string();
    // Waiting doesn't fill up an empty account, or one that's used up what it gets for the day.
    if ["quota", "billing", "balance", "insufficient", "daily", "monthly"].iter().any(|w| t.to_lowercase().contains(w)) {
        return false;
    }
    ["Couldn't reach the model", "reply was cut off", "returned an error (5", "hit a rate or credit limit", "spent its whole reply thinking"].iter().any(|p| t.contains(p))
}

/// Whether the service said there were too many requests. Its count starts over every minute.
pub fn too_many(e: &anyhow::Error) -> bool {
    e.to_string().contains("hit a rate or credit limit")
}

/// Like `stream`, but when nothing has come for `patience`, asks a second time beside it and
/// goes with whichever starts to answer first. Services that share their machines sometimes
/// leave one request hanging while they answer the next one at once.
pub async fn stream_surely(m: &Model, system: &str, msgs: &[Msg], effort: Effort, patience: Duration, tx: Sender<String>) -> Result<()> {
    let ((t1, mut r1), (t2, mut r2)) = (tokio::sync::mpsc::channel(256), tokio::sync::mpsc::channel(256));
    // Asking twice only makes it worse when there were too many requests already.
    let patience = if crowded().lock().is_some_and(|t| t.elapsed() < CROWDED) { patience * 5 } else { patience };
    let a = stream(m, system, msgs, effort, t1);
    let b = async {
        tokio::time::sleep(patience).await;
        stream(m, system, msgs, effort, t2).await
    };
    tokio::pin!(a, b);
    let t0 = Instant::now();
    let (mut won, mut end_a, mut end_b): (u8, Option<Result<()>>, Option<Result<()>>) = (0, None, None);
    loop {
        let text = tokio::select! {
            biased;
            Some(t) = r1.recv(), if won != 2 => { won = 1; t }
            Some(t) = r2.recv(), if won != 1 => { won = 2; t }
            r = &mut a, if end_a.is_none() && won != 2 => {
                // An answer that came before the second try is the answer.
                if won == 0 && (r.is_ok() || t0.elapsed() < patience) && r1.is_empty() {
                    return r;
                }
                end_a = Some(r);
                continue;
            }
            r = &mut b, if end_b.is_none() && won != 1 => { end_b = Some(r); continue }
            else => return if won == 2 { end_b } else { end_a }.unwrap_or(Ok(())),
        };
        if tx.send(text).await.is_err() {
            return Ok(());
        }
    }
}

/// Whether this piece of a reply is the model thinking.
fn thinks(wire: Wire, v: &Value) -> bool {
    let has = |v: &Value| v.as_str().is_some_and(|t| !t.is_empty());
    match wire {
        Wire::OpenAi => ["reasoning_content", "reasoning"].iter().any(|k| has(&v["choices"][0]["delta"][*k])),
        Wire::Anthropic => v["delta"]["type"] == "thinking_delta" || v["content_block"]["type"] == "thinking",
        Wire::Gemini => v["candidates"][0]["content"]["parts"][0]["thought"] == true,
        Wire::Responses => v["type"].as_str().is_some_and(|t| t.starts_with("response.reasoning")) || v["item"]["type"] == "reasoning",
    }
}

/// The model with what it takes to get in: for a ChatGPT plan, a pass that lasts an hour.
async fn pass(m: &Model, refused: Option<&str>) -> Result<Model> {
    let key = if m.provider == chatgpt::ID && !is_local(&m.base) { chatgpt::token(refused).await? } else { m.key.clone() };
    Ok(Model { key, ..m.clone() })
}

/// Streams the reply's text into `tx`, and an empty piece as long as the model thinks. Dropping the receiver cancels the request.
pub async fn stream(m: &Model, system: &str, msgs: &[Msg], effort: Effort, tx: Sender<String>) -> Result<()> {
    let options = effort_options(m.wire, &m.name, effort);
    let qkey = format!("{}|{}|{:?}", m.provider, m.name, effort);
    let mut q = quirks().lock().get(&qkey).copied().unwrap_or_default();
    let url = match m.wire {
        Wire::OpenAi => format!("{}/chat/completions", m.base),
        Wire::Responses => format!("{}/responses", m.base),
        Wire::Anthropic => format!("{}/messages", m.base),
        Wire::Gemini => format!("{}/models/{}:streamGenerateContent?alt=sse", m.base, m.name),
    };

    let mut pass = pass(m, None).await?;
    let mut renewed = false;
    let mut transient = 0;
    let mut stalls = 0;
    let mut blind = false;
    'attempt: loop {
        let resp = loop {
            let req = auth(http(&url).post(&url), &pass).json(&body(m, system, msgs, options.get(q.effort_idx), q));
            let resp = match req.send().await {
                Ok(r) => r,
                Err(e) if e.is_connect() && is_local(&m.base) => {
                    bail!("Nothing is answering at {}. Is the local model server running?", m.base)
                }
                Err(e) if e.is_connect() && e.is_timeout() && stalls < 3 => {
                    stalls += 1;
                    continue;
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
            if status == 401 && !renewed && m.provider == chatgpt::ID {
                renewed = true;
                pass = self::pass(m, Some(&pass.key)).await?;
                continue;
            }
            if status == 429 {
                *crowded().lock() = Some(Instant::now());
            }
            let wait = resp.headers().get("retry-after").and_then(|v| v.to_str().ok()?.parse::<u64>().ok());
            let raw = resp.text().await.unwrap_or_default();
            // A short queue is worth waiting out. A long one is worth telling the user about.
            if let (429, Some(s @ 0..=8), true) = (status, wait, transient < 2) {
                transient += 1;
                tokio::time::sleep(Duration::from_millis(s * 1000 + 200)).await;
                continue;
            }
            // Crowded services refuse at random, within a moment, and take the next one. An empty
            // account refuses everything.
            if status == 429 && wait.is_none() && transient < 2 && passing(&explain(status, &raw, m)) {
                transient += 1;
                tokio::time::sleep(Duration::from_millis(400 * transient)).await;
                continue;
            }
            // It may be only the picture they can't handle, so go on without it at once instead
            // of making the user wait for more tries.
            if matches!(status, 500 | 502 | 503 | 529) && !q.no_images && msgs.iter().any(|m| m.image.is_some()) {
                q.no_images = true;
                blind = true;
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
            } else if about_images(&low)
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
        quirks().lock().insert(qkey.clone(), Quirks { no_images: q.no_images && !blind, ..q });
        let id = format!("{}|{}", m.provider, m.name);
        if blind {
            let mut all = picture_trouble().lock();
            let rest = all.get(&id).map_or(PICTURE_REST, |(_, last)| (*last * 2).min(LONGEST_REST));
            all.insert(id, (Instant::now(), rest));
        } else if !q.no_images && msgs.iter().any(|m| m.image.is_some()) {
            picture_trouble().lock().remove(&id);
        }

        let mut bytes = resp.bytes_stream();
        let mut buf: Vec<u8> = Vec::new();
        let (mut sent, mut full, mut whole) = (false, false, m.wire != Wire::Responses);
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
                // NVIDIA accepts the request first and only then says that the model can't see.
                if !sent && !q.no_images && msgs.iter().any(|m| m.image.is_some()) && !v["error"].is_null() && about_images(&v.to_string()) {
                    q.no_images = true;
                    quirks().lock().insert(qkey.clone(), q);
                    continue 'attempt;
                }
                full |= out_of_room(m.wire, &v);
                whole |= v["type"] == "response.completed" || v["type"] == "response.incomplete";
                // Nothing to read, but it's a sign that this one is at work.
                if !sent && thinks(m.wire, &v) && tx.send(String::new()).await.is_err() {
                    return Ok(());
                }
                if let Some(text) = delta(m, &v)? {
                    sent |= !text.is_empty();
                    if !text.is_empty() && tx.send(text).await.is_err() {
                        return Ok(());
                    }
                }
            }
        }
        if !whole {
            if !sent && transient < 2 {
                transient += 1;
                continue 'attempt;
            }
            bail!("The model's reply was cut off");
        }
        if full && !sent {
            bail!("{} spent its whole reply thinking and never got to act. Try the Instant setting or another model.", m.name);
        }
        return Ok(());
    }
}

/// Whether an error is about the screenshot that came along.
fn about_images(error: &str) -> bool {
    let low = error.to_lowercase();
    ["image", "multimodal", "vision", "content must be a string"].iter().any(|w| low.contains(w))
}

/// The reply ended because it hit the length limit.
fn out_of_room(wire: Wire, v: &Value) -> bool {
    match wire {
        Wire::OpenAi => v["choices"][0]["finish_reason"] == "length",
        Wire::Anthropic => v["delta"]["stop_reason"] == "max_tokens",
        Wire::Responses => v["type"] == "response.incomplete",
        Wire::Gemini => v["candidates"][0]["finishReason"] == "MAX_TOKENS",
    }
}

fn delta(m: &Model, v: &Value) -> Result<Option<String>> {
    if m.wire == Wire::Responses {
        let e = if v["type"] == "error" && v["error"].is_null() { v } else if v["type"] == "response.failed" { &v["response"]["error"] } else { &v["error"] };
        if !e.is_null() {
            let detail = e["message"].as_str().unwrap_or("The model couldn't finish its reply.");
            return Err(plan_trouble(0, e["code"].as_str().unwrap_or(""), detail));
        }
        let ours = v["type"] == "response.output_text.delta";
        return Ok(v["delta"].as_str().filter(|_| ours).map(String::from));
    }
    if !v["error"].is_null() {
        bail!("{}", error_text(&v.to_string()));
    }
    Ok(match m.wire {
        Wire::OpenAi | Wire::Responses => v["choices"][0]["delta"]["content"].as_str().map(String::from),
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
    let m = &pass(m, None).await?;
    let url = match m.wire {
        Wire::OpenAi | Wire::Responses => format!("{}/models", m.base),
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
        // In OpenAI's own order, best first.
        Wire::Responses => {
            let shown = v["models"].as_array().into_iter().flatten().filter(|m| m["visibility"] == "list");
            return Ok(shown.filter_map(|m| m["slug"].as_str()).map(String::from).collect());
        }
        _ => v["data"].as_array().into_iter().flatten().filter_map(|m| m["id"].as_str()).map(String::from).collect(),
    };
    const NOT_CHAT: &[&str] = &["embed", "whisper", "tts", "dall-e", "moderation", "transcribe", "image", "imagen", "veo", "sora", "audio", "realtime", "guard", "rerank", "aqa", "orpheus", "nvclip", "detector", "gliner", "riva"];
    out.retain(|n| !NOT_CHAT.iter().any(|x| n.to_lowercase().contains(x)));
    if m.wire != Wire::Anthropic {
        out.sort();
    }
    out.dedup();
    Ok(out)
}

/// NVIDIA lists its models to anyone, so a wrong key only shows once something is asked.
pub async fn check_key(m: &Model) -> Result<()> {
    let ask = json!({"model": m.name, "max_tokens": 1, "messages": [{"role": "user", "content": "hi"}]});
    let sent = auth(http(&m.base).post(format!("{}/chat/completions", m.base)), m).json(&ask).timeout(Duration::from_secs(10)).send().await;
    match sent {
        Ok(r) if matches!(r.status().as_u16(), 401 | 403) => {
            let status = r.status().as_u16();
            Err(explain(status, &r.text().await.unwrap_or_default(), m))
        }
        // Busy or slow says nothing about the key.
        _ => Ok(()),
    }
}

/// Speech to text. `m.name` is the transcription model.
pub async fn transcribe(m: &Model, wav: Vec<u8>) -> Result<String> {
    overtake(Duration::from_millis(2200), || transcribe_patiently(m, wav.clone())).await
}

/// Runs a request, and if it hangs for `patience`, a second one beside it. The first answer wins.
pub(crate) async fn overtake<T, F: std::future::Future<Output = Result<T>>>(patience: Duration, ask: impl Fn() -> F) -> Result<T> {
    let first = ask();
    tokio::pin!(first);
    if let Ok(r) = tokio::time::timeout(patience, &mut first).await {
        return r;
    }
    let second = ask();
    tokio::pin!(second);
    tokio::select! {
        r = &mut first => if r.is_ok() { r } else { second.await },
        r = &mut second => if r.is_ok() { r } else { first.await },
    }
}

async fn transcribe_patiently(m: &Model, wav: Vec<u8>) -> Result<String> {
    for wait in [0, 1000, 2000] {
        match transcribe_once(m, wav.clone()).await {
            Err(e) if never_left(&e) => continue,
            // Too many requests this minute. Dropping what was said would be worse than being late.
            Err(e) if e.is::<Busy>() => tokio::time::sleep(Duration::from_millis(wait + 700)).await,
            r => return r,
        }
    }
    transcribe_once(m, wav).await
}

/// The provider's answer to too many requests.
#[derive(Debug)]
struct Busy(String);

impl std::fmt::Display for Busy {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Busy {}

async fn transcribe_once(m: &Model, wav: Vec<u8>) -> Result<String> {
    use base64::{engine::general_purpose::STANDARD, Engine};
    const ASK: &str = "Transcribe this speech exactly, in the language spoken. Reply with only the words. The speaker may start with the name SkyShot. If there is no speech, only noise or music, reply with nothing.";
    let resp = match m.wire {
        // NVIDIA has no transcription address. One of its chat models listens instead.
        Wire::OpenAi if m.provider == "nvidia" => auth(http(&m.base).post(format!("{}/chat/completions", m.base)), m).json(&json!({
            "model": m.name,
            "max_tokens": 1024,
            "temperature": 0,
            "chat_template_kwargs": {"enable_thinking": false},
            "messages": [{"role": "user", "content": [
                {"type": "text", "text": ASK},
                {"type": "input_audio", "input_audio": {"data": STANDARD.encode(wav), "format": "wav"}},
            ]}],
        })),
        Wire::OpenAi => {
            let part = reqwest::multipart::Part::bytes(wav).file_name("speech.wav").mime_str("audio/wav")?;
            let form = reqwest::multipart::Form::new().text("model", m.name.clone()).part("file", part);
            auth(http(&m.base).post(format!("{}/audio/transcriptions", m.base)), m).multipart(form)
        }
        Wire::Gemini => {
            auth(http(&m.base).post(format!("{}/models/{}:generateContent", m.base, m.name)), m).json(&json!({
                "contents": [{"role": "user", "parts": [
                    {"text": ASK},
                    {"inlineData": {"mimeType": "audio/wav", "data": STANDARD.encode(wav)}},
                ]}],
            }))
        }
        Wire::Anthropic | Wire::Responses => bail!("This provider has no speech-to-text"),
    }
    .timeout(Duration::from_secs(20))
    .send()
    .await
    .context("Couldn't reach the speech service")?;
    let status = resp.status();
    let raw = resp.text().await?;
    if !status.is_success() {
        let e = explain(status.as_u16(), &raw, m);
        return Err(if status.as_u16() == 429 { Busy(e.to_string()).into() } else { e });
    }
    let v: Value = serde_json::from_str(&raw)?;
    let text = match m.wire {
        Wire::Gemini => v["candidates"][0]["content"]["parts"].as_array().into_iter().flatten().filter_map(|p| p["text"].as_str()).collect(),
        Wire::OpenAi if m.provider == "nvidia" => v["choices"][0]["message"]["content"].as_str().unwrap_or("").to_string(),
        _ => v["text"].as_str().unwrap_or("").to_string(),
    };
    Ok(text.trim().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_hanging_request_is_overtaken() {
        let rt = tokio::runtime::Builder::new_current_thread().enable_time().start_paused(true).build().unwrap();
        let run = |times: [u64; 2], fails: [bool; 2]| {
            let n = std::cell::Cell::new(0);
            let r = rt.block_on(overtake(Duration::from_millis(20), || {
                let i = n.replace(n.get() + 1);
                async move {
                    tokio::time::sleep(Duration::from_millis(times[i])).await;
                    if fails[i] { bail!("no") } else { Ok(i) }
                }
            }));
            (r.ok(), n.get())
        };
        assert_eq!(run([1, 1], [false; 2]), (Some(0), 1), "a quick answer needs no second request");
        assert_eq!(run([400, 5], [false; 2]), (Some(1), 2));
        assert_eq!(run([60, 5], [false, true]), (Some(0), 2), "a failure doesn't count as an answer");
        assert_eq!(run([1, 1], [true, false]), (None, 1), "nor is a plain failure asked again here");
    }
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    const HELLO: &str = "data: {\"choices\":[{\"delta\":{\"content\":\"hello\"}}]}\n\n";

    fn reply(status: &str, extra: &str, body: &str) -> String {
        format!("HTTP/1.1 {status}\r\ncontent-length: {}\r\n{extra}connection: close\r\n\r\n{body}", body.len())
    }

    /// Serves `replies` in order, one per connection. Returns the text and the requests seen.
    async fn talk(name: &str, replies: Vec<String>) -> (Result<String>, Vec<String>) {
        talk_with(name, None, replies).await
    }

    async fn serve(replies: Vec<String>) -> (String, tokio::task::JoinHandle<Vec<String>>) {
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
        (base, server)
    }

    async fn talk_with(name: &str, image: Option<&str>, replies: Vec<String>) -> (Result<String>, Vec<String>) {
        let (base, server) = serve(replies).await;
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
    async fn speaks_the_format_a_chatgpt_plan_needs() {
        const DONE: &str = "data: {\"type\":\"response.reasoning_summary_text.delta\",\"delta\":\"hm\"}\n\ndata: {\"type\":\"response.output_text.delta\",\"delta\":\"hello\"}\n\ndata: {\"type\":\"response.completed\",\"response\":{}}\n\n";
        const SPENT: &str = "data: {\"type\":\"response.failed\",\"response\":{\"error\":{\"code\":\"subscription_sharing_usage_limit_exceeded\",\"message\":\"no\"}}}\n\n";
        const HALF: &str = "data: {\"type\":\"response.output_text.delta\",\"delta\":\"he\"}\n\n";
        async fn ask(name: &str, replies: Vec<String>) -> (Result<String>, Vec<Value>) {
            let (base, server) = serve(replies).await;
            let m = Model { provider: "chatgpt".into(), wire: Wire::Responses, base, key: "k".into(), name: name.into() };
            let (tx, mut rx) = tokio::sync::mpsc::channel(64);
            let msgs = [(Role::User, Some("QUJD")), (Role::Assistant, None), (Role::User, None)].map(|(role, i)| Msg { role, text: "t".into(), image: i.map(String::from) });
            let r = stream(&m, "rules", &msgs, Effort::Instant, tx).await;
            let mut out = String::new();
            while let Some(t) = rx.recv().await {
                out.push_str(&t);
            }
            (r.map(|_| out), server.await.unwrap().iter().map(|b| serde_json::from_str(b).unwrap()).collect())
        }
        let refused = r#"{"error":{"code":"subscription_sharing_unsupported_capability","param":"reasoning.effort","message":"no such effort"}}"#;
        let (r, seen) = ask("t-plan", vec![reply("400 Bad Request", "", refused), reply("200 OK", "", DONE)]).await;
        assert_eq!((r.unwrap().as_str(), seen.len()), ("hello", 2));
        let b = &seen[0];
        assert!(b["store"] == false && b["stream"] == true && b["instructions"] == "rules");
        assert_eq!((&b["input"][0]["content"][1]["image_url"], &b["input"][1]["content"][0]["type"]), (&json!("data:image/jpeg;base64,QUJD"), &json!("output_text")));
        assert_eq!((&b["reasoning"]["effort"], &seen[1]["reasoning"]["effort"]), (&json!("none"), &json!("minimal")));
        // OpenAI refuses requests with these.
        assert!(["max_output_tokens", "temperature", "user", "metadata", "previous_response_id"].iter().all(|k| b.get(*k).is_none()));
        // Out of allowance: said once, and not tried again.
        let e = ask("t-spent", vec![reply("200 OK", "", SPENT)]).await.0.unwrap_err();
        assert!(e.to_string().contains("usage limit") && !passing(&e), "{e}");
        let raw = r#"{"error":{"code":"subscription_sharing_usage_limit_exceeded","message":"no"}}"#;
        let (e, seen) = ask("t-spent2", vec![reply("429 Too Many Requests", "", raw)]).await;
        assert!(e.unwrap_err().to_string().contains("usage limit") && seen.len() == 1);
        // A reply counts only when it says it's complete.
        assert!(passing(&ask("t-half", vec![reply("200 OK", "", HALF)]).await.0.unwrap_err()));
    }

    #[tokio::test]
    async fn asks_again_when_the_connection_drops_before_any_words() {
        let dropped = "HTTP/1.1 200 OK\r\ncontent-length: 500\r\n\r\n: hold on\n\n".to_string();
        let (r, seen) = talk("t-drop", vec![dropped, reply("200 OK", "", HELLO)]).await;
        assert_eq!((r.unwrap().as_str(), seen.len()), ("hello", 2));
    }

    #[tokio::test]
    async fn asks_beside_a_request_that_hangs() {
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}/v1", l.local_addr().unwrap());
        let server = tokio::spawn(async move {
            // The first one is taken and never answered.
            let (hangs, _) = l.accept().await.unwrap();
            let (mut s, _) = l.accept().await.unwrap();
            let _ = s.read(&mut [0; 4096]).await;
            s.write_all(reply("200 OK", "", HELLO).as_bytes()).await.unwrap();
            hangs
        });
        let m = Model { provider: "custom".into(), wire: Wire::OpenAi, base, key: String::new(), name: "t-hang".into() };
        let (tx, mut rx) = tokio::sync::mpsc::channel(64);
        let msg = [Msg { role: Role::User, text: "hi".into(), image: None }];
        let ask = stream_surely(&m, "s", &msg, Effort::Instant, Duration::from_millis(100), tx);
        tokio::time::timeout(Duration::from_secs(5), ask).await.expect("it waited for the one that hangs").unwrap();
        assert_eq!(rx.recv().await.as_deref(), Some("hello"));
        assert_eq!(rx.recv().await, None, "only one of the two answers counts");
        drop(server);
    }

    #[tokio::test]
    async fn shows_that_it_is_thinking() {
        let body = "data: {\"choices\":[{\"delta\":{\"role\":\"assistant\",\"content\":\"\"}}]}\n\ndata: {\"choices\":[{\"delta\":{\"reasoning_content\":\"hm\"}}]}\n\n".to_string() + HELLO;
        let (base, server) = serve(vec![reply("200 OK", "", &body)]).await;
        let m = Model { provider: "custom".into(), wire: Wire::OpenAi, base, key: String::new(), name: "t-think".into() };
        let (tx, mut rx) = tokio::sync::mpsc::channel(64);
        stream(&m, "s", &[Msg { role: Role::User, text: "hi".into(), image: None }], Effort::Instant, tx).await.unwrap();
        assert_eq!((rx.recv().await.as_deref(), rx.recv().await.as_deref()), (Some(""), Some("hello")));
        server.await.unwrap();
    }

    #[tokio::test]
    async fn tries_again_at_once_when_it_is_crowded() {
        let no = || reply("429 Too Many Requests", "", "{\"title\":\"Too Many Requests\"}");
        assert_eq!(talk("t-crowd", vec![no(), no(), reply("200 OK", "", HELLO)]).await.0.unwrap(), "hello");
        let broke = reply("429 Too Many Requests", "", "{\"error\":\"insufficient_quota\"}");
        assert_eq!(talk("t-broke", vec![broke]).await.1.len(), 1);
    }

    #[test]
    fn has_stand_ins_only_where_they_share_the_key() {
        let m = |provider: &str, base: &str| Model { provider: provider.into(), wire: Wire::OpenAi, base: base.into(), key: "k".into(), name: "thinkingmachines/inkling-2-mini".into() };
        let team = with_stand_ins(&m("nvidia", "https://integrate.api.nvidia.com/v1"));
        assert!(team.len() == 2 && team[0].name.contains("inkling") && team[1..].iter().all(|t| !t.name.contains("inkling") && t.key == "k"));
        assert_eq!((with_stand_ins(&m("nvidia", "https://my.own/v1")).len(), with_stand_ins(&m("openai", "https://api.openai.com/v1")).len()), (1, 1));
    }

    #[test]
    fn knows_what_passes() {
        for (e, yes) in [
            ("Couldn't reach the model. Check your internet connection", true),
            ("NVIDIA returned an error (503): overloaded", true),
            ("The API key was refused (401)", false),
            ("NVIDIA says you've hit a rate or credit limit. (Too Many Requests)", true),
            ("OpenAI says you've hit a rate or credit limit. (insufficient_quota)", false),
            ("NVIDIA says you've hit a rate or credit limit. (Per-user daily cap of $0.50 reached; resets at UTC midnight)", false),
        ] {
            assert_eq!(passing(&anyhow::anyhow!(e.to_string())), yes, "{e}");
        }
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

    #[test]
    fn lets_claude_keep_what_no_longer_changes() {
        let m = Model { provider: "anthropic".into(), wire: Wire::Anthropic, base: String::new(), key: String::new(), name: "claude".into() };
        let say = |role, text: &str| Msg { role, text: text.into(), image: None };
        let marks = |msgs: &[Msg]| {
            let b = body(&m, "rules", msgs, None, Quirks::default());
            assert_eq!(b["system"][0]["text"], "rules");
            assert!(b["system"][0]["cache_control"].is_object());
            b["messages"].as_array().unwrap().iter().map(|x| x["content"][0]["cache_control"].is_object()).collect::<Vec<_>>()
        };
        assert_eq!(marks(&[say(Role::User, "go")]), [false]);
        assert_eq!(marks(&[say(Role::User, "go"), say(Role::Assistant, "click"), say(Role::User, "SCREEN")]), [false, true, false]);
    }

    #[tokio::test]
    async fn drops_a_length_limit_the_model_rejects() {
        let no = reply("400 Bad Request", "", "{\"error\":{\"message\":\"max_tokens is too large: 8192\"}}");
        let (r, seen) = talk("t-max", vec![no, reply("200 OK", "", HELLO)]).await;
        assert_eq!(r.unwrap(), "hello");
        assert!(seen[0].contains("8192") && !seen[1].contains("8192"));
    }

    #[test]
    fn speaks_deepseeks_dialect() {
        let m = |name: &str| Model { provider: "deepseek".into(), wire: Wire::OpenAi, base: "https://api.deepseek.com/v1".into(), key: "k".into(), name: name.into() };
        let flash = m("deepseek-flash");
        let msg = [Msg { role: Role::User, text: "hi".into(), image: Some("AAAA".into()) }];
        let b = body(&flash, "s", &msg, effort_options(flash.wire, &flash.name, Effort::Instant).first(), Quirks::default());
        // Without this it thinks for a long time before every step.
        assert_eq!(b["reasoning_effort"], "none");
        assert!(b["max_tokens"].is_number() && b["max_completion_tokens"].is_null());
        assert!(b["messages"][1]["content"][1]["image_url"]["url"].as_str().unwrap().starts_with("data:image/jpeg;base64,"));
        assert!(sees(&flash) && !sees(&m("deepseek-v4-pro")));
        // An empty account doesn't fill up by asking again.
        assert!(!passing(&explain(402, r#"{"error":{"message":"Insufficient Balance"}}"#, &flash)));
    }

    #[tokio::test]
    async fn drops_the_screenshot_for_a_text_only_model() {
        let no = reply("400 Bad Request", "", "{\"error\":{\"message\":\"'messages.1' : for 'role:user' the following must be satisfied[('messages[1].content' : messages[1].content must be a string)]\"}}");
        let (r, seen) = talk_with("t-text-only", Some("AAAA"), vec![no, reply("200 OK", "", HELLO)]).await;
        assert_eq!(r.unwrap(), "hello");
        assert!(seen[0].contains("image_url") && !seen[1].contains("image_url"));
    }

    #[tokio::test]
    async fn drops_the_screenshot_when_told_inside_the_reply() {
        let no = "data: {\"error\":{\"message\":\"Received multimodal data but multimodal processing is not enabled.\"}}\n\n";
        let (r, seen) = talk_with("t-text-only-late", Some("AAAA"), vec![reply("200 OK", "", no), reply("200 OK", "", HELLO)]).await;
        assert_eq!(r.unwrap(), "hello");
        assert!(seen[0].contains("image_url") && !seen[1].contains("image_url"));
    }

    #[tokio::test]
    async fn goes_on_without_the_picture_when_only_that_fails() {
        let no = || reply("503 Service Unavailable", "", "{\"error\":\"screening is unavailable\"}");
        let m = |name: &str| Model { provider: "custom".into(), wire: Wire::OpenAi, base: String::new(), key: String::new(), name: name.into() };
        assert!(sees(&m("t-pictures-down")));
        let (r, seen) = talk_with("t-pictures-down", Some("AAAA"), vec![no(), reply("200 OK", "", HELLO)]).await;
        assert_eq!(r.unwrap(), "hello");
        assert!(seen[0].contains("image_url") && !seen[1].contains("image_url") && seen[1].contains("Go by the list"));
        assert!(!sees(&m("t-pictures-down")) && sees(&m("t-pictures")), "only that model rests from pictures");
        // Longer the next time, and forgotten once a picture gets through.
        let rest = || picture_trouble().lock().get("custom|t-pictures-down").map(|(_, r)| *r);
        assert_eq!(rest(), Some(PICTURE_REST));
        talk_with("t-pictures-down", Some("AAAA"), vec![no(), reply("200 OK", "", HELLO)]).await.0.unwrap();
        assert_eq!(rest(), Some(PICTURE_REST * 2));
        talk_with("t-pictures-down", Some("AAAA"), vec![reply("200 OK", "", HELLO)]).await.0.unwrap();
        assert_eq!(rest(), None);
        assert!(sees(&m("t-pictures-down")));
    }

    #[tokio::test]
    async fn says_so_when_thinking_used_up_the_reply() {
        let b = "data: {\"choices\":[{\"delta\":{},\"finish_reason\":\"length\"}]}\n\n";
        let e = talk("t-think", vec![reply("200 OK", "", b)]).await.0.unwrap_err().to_string();
        assert!(e.contains("thinking"), "{e}");
    }

    #[tokio::test]
    async fn nvidia_hears_through_a_chat_model() {
        let (base, server) = serve(vec![reply("200 OK", "", "{\"choices\":[{\"message\":{\"content\":\" Open Notepad. \"}}]}")]).await;
        let m = Model { provider: "nvidia".into(), wire: Wire::OpenAi, base, key: String::new(), name: "omni".into() };
        assert_eq!(transcribe(&m, vec![1, 2, 3]).await.unwrap(), "Open Notepad.");
        assert!(server.await.unwrap()[0].contains("input_audio"));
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
