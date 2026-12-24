//! Settings live in %APPDATA%\SkyShot\settings.json. API keys never do: they go in
//! Windows Credential Manager.

use std::collections::BTreeMap;
use std::path::PathBuf;

use anyhow::{bail, Result};
use serde::{Deserialize, Serialize};

use crate::provider::{preset, Effort, Model, PRESETS};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub provider: String,
    /// Chosen model per provider, so switching back and forth remembers each one.
    pub models: BTreeMap<String, String>,
    /// Base URL overrides, for custom and local servers.
    pub bases: BTreeMap<String, String>,
    pub effort: Effort,
    pub vision: bool,
    /// Ask before risky actions such as sending, deleting or paying.
    pub ask_first: bool,
    pub voice_replies: bool,
    /// Empty = pick automatically from the keys on file.
    pub stt_provider: String,
    pub stt_model: String,
    /// "system", "dark" or "light"
    pub theme: String,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            provider: String::new(),
            models: BTreeMap::from([("anthropic".into(), "claude-opus-5-6".into())]),
            bases: BTreeMap::new(),
            effort: Effort::Instant,
            vision: true,
            ask_first: true,
            voice_replies: false,
            stt_provider: String::new(),
            stt_model: String::new(),
            theme: "system".into(),
        }
    }
}

fn path() -> PathBuf {
    let base = std::env::var_os("SKYSHOT_CONFIG_DIR").map(PathBuf::from);
    base.unwrap_or_else(|| PathBuf::from(std::env::var_os("APPDATA").unwrap_or_default()).join("SkyShot")).join("settings.json")
}

fn entry(provider: &str) -> Option<keyring::Entry> {
    keyring::Entry::new("SkyShot", provider).ok()
}

pub fn key(provider: &str) -> String {
    if let Some(k) = entry(provider).and_then(|e| e.get_password().ok()).filter(|k| !k.is_empty()) {
        return k;
    }
    preset(provider).filter(|p| !p.env.is_empty()).and_then(|p| std::env::var(p.env).ok()).unwrap_or_default()
}

pub fn set_key(provider: &str, value: &str) -> Result<()> {
    if preset(provider).is_none() {
        bail!("unknown provider");
    }
    let Some(e) = entry(provider) else { bail!("Windows Credential Manager isn't available") };
    let value = value.trim();
    if value.is_empty() {
        let _ = e.delete_credential();
    } else {
        e.set_password(value)?;
    }
    Ok(())
}

impl Config {
    pub fn load() -> Self {
        let mut c: Config = std::fs::read(path()).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        if c.provider.is_empty() {
            c.provider = PRESETS.iter().find(|p| !p.local && !key(p.id).is_empty()).map_or("", |p| p.id).into();
        }
        c
    }

    pub fn save(&self) -> Result<()> {
        let p = path();
        std::fs::create_dir_all(p.parent().unwrap())?;
        let tmp = p.with_extension("tmp");
        std::fs::write(&tmp, serde_json::to_vec_pretty(self)?)?;
        std::fs::rename(tmp, p)?;
        Ok(())
    }

    pub fn endpoint(&self, provider: &str) -> Result<Model> {
        let Some(p) = preset(provider) else { bail!("Connect a model first: open Settings and add a key.") };
        let base = self.bases.get(provider).map(|s| s.trim().trim_end_matches('/')).filter(|s| !s.is_empty()).unwrap_or(p.base);
        if base.is_empty() {
            bail!("Add the address of your custom endpoint in Settings.");
        }
        if !base.starts_with("https://") && !base.starts_with("http://") {
            bail!("The endpoint address must start with http:// or https://");
        }
        let key = key(provider);
        if key.is_empty() && !p.local {
            bail!("Add your {} key in Settings.", p.name);
        }
        Ok(Model { provider: provider.into(), wire: p.wire, base: base.into(), key, name: String::new() })
    }

    pub fn model(&self) -> Result<Model> {
        let mut m = self.endpoint(&self.provider)?;
        m.name = self.models.get(&self.provider).cloned().unwrap_or_default();
        if m.name.is_empty() {
            bail!("Pick a model from the menu at the top.");
        }
        Ok(m)
    }

    pub fn speech(&self) -> Result<Model> {
        let id = if !self.stt_provider.is_empty() {
            self.stt_provider.clone()
        } else {
            let able = |id: &str| preset(id).is_some_and(|p| !p.stt.is_empty()) && !key(id).is_empty();
            let auto = if able(&self.provider) { Some(self.provider.clone()) } else { ["groq", "openai", "google", "mistral"].iter().find(|p| able(p)).map(|s| s.to_string()) };
            match auto {
                Some(a) => a,
                None => bail!("Voice needs a Groq, OpenAI, Gemini or Mistral key. Add one in Settings."),
            }
        };
        let mut m = self.endpoint(&id)?;
        m.name = if self.stt_model.is_empty() { preset(&id).map_or("", |p| p.stt).into() } else { self.stt_model.clone() };
        if m.name.is_empty() {
            bail!("Choose a speech model in Settings.");
        }
        Ok(m)
    }
}
