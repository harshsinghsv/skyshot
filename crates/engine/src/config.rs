//! Settings live in %APPDATA%\SkyShot\settings.json. API keys never do: they go in
//! the system's own key store.

use std::collections::BTreeMap;
use std::path::PathBuf;

use anyhow::{bail, Result};
use serde::{Deserialize, Serialize};

use crate::provider::{is_local, preset, Effort, Model, PRESETS};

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
    /// Act only on what is said to SkyShot by name. Otherwise a model judges what was meant for
    /// it. Was `by_name`, which was on for everyone, so that one is no longer read.
    pub name_only: bool,
    /// Empty = pick automatically from the keys on file.
    pub stt_provider: String,
    pub stt_model: String,
    /// The language to listen for when speech is worked out on this computer.
    pub speech_lang: String,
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
            name_only: false,
            stt_provider: String::new(),
            stt_model: String::new(),
            speech_lang: "en".into(),
            theme: "light".into(),
        }
    }
}

pub fn dir() -> PathBuf {
    std::env::var_os("SKYSHOT_CONFIG_DIR").map_or_else(crate::sys::settings_dir, PathBuf::from)
}

fn path() -> PathBuf {
    dir().join("settings.json")
}

/// Runs `f` on a key's slot in the system's own key store. On its own thread, because the
/// Linux store can't be used from inside an async task.
fn slot<T: Send>(provider: &str, f: impl FnOnce(keyring::Entry) -> T + Send) -> Option<T> {
    std::thread::scope(|s| s.spawn(|| keyring::Entry::new("SkyShot", provider).ok().map(f)).join().ok().flatten())
}

/// Windows keeps at most 1280 letters in one place, and sign-ins can be longer.
const PIECE: usize = 1000;

fn piece(name: &str, i: usize) -> String {
    if i == 0 { name.into() } else { format!("{name}.{i}") }
}

pub(crate) fn long_secret(name: &str) -> String {
    let mut all = String::new();
    for i in 0.. {
        let part = slot(&piece(name, i), |e| e.get_password().ok()).flatten().unwrap_or_default();
        all.push_str(&part);
        if part.len() < PIECE {
            break;
        }
    }
    all
}

/// Only for plain ASCII. An empty `value` removes it.
pub(crate) fn set_long_secret(name: &str, value: &str) -> Result<()> {
    if !value.is_ascii() {
        bail!("Couldn't save the sign-in.");
    }
    // The last piece is always a short one, which is how reading knows where to stop.
    let ends = value.len() / PIECE;
    for i in (0..=ends).rev() {
        let part = &value[i * PIECE..value.len().min((i + 1) * PIECE)];
        let done = slot(&piece(name, i), |e| if part.is_empty() { let _ = e.delete_credential(); Ok(()) } else { e.set_password(part) });
        if !matches!(done, Some(Ok(()))) {
            bail!("Couldn't use {} to save the sign-in.", crate::sys::KEY_STORE);
        }
    }
    // What a longer one left behind.
    for i in ends + 1.. {
        if slot(&piece(name, i), |e| e.delete_credential().is_ok()) != Some(true) {
            break;
        }
    }
    Ok(())
}

pub fn key(provider: &str) -> String {
    if let Some(k) = slot(provider, |e| e.get_password().ok()).flatten().filter(|k| !k.is_empty()) {
        return k;
    }
    preset(provider).filter(|p| !p.env.is_empty()).and_then(|p| std::env::var(p.env).ok()).unwrap_or_default()
}

pub fn set_key(provider: &str, value: &str) -> Result<()> {
    if preset(provider).is_none() {
        bail!("unknown provider");
    }
    let value = value.trim();
    let done = slot(provider, |e| {
        if value.is_empty() {
            let _ = e.delete_credential();
            return Ok(());
        }
        e.set_password(value)
    });
    match done {
        Some(Ok(())) => Ok(()),
        _ => bail!("Couldn't use {} to save the key.", crate::sys::KEY_STORE),
    }
}

/// Accepts an address the way people paste it: no scheme, no `/v1`, or the full request URL.
fn tidy_base(raw: &str, add_v1: bool) -> Result<String> {
    let mut b = raw.trim().trim_end_matches('/').to_string();
    if !b.contains("://") {
        b = format!("{}://{b}", if is_local(&format!("http://{b}")) { "http" } else { "https" });
    }
    if !b.starts_with("https://") && !b.starts_with("http://") {
        bail!("The endpoint address must start with http:// or https://");
    }
    for tail in ["/chat/completions", "/models"] {
        b.truncate(b.strip_suffix(tail).unwrap_or(&b).len());
    }
    if add_v1 && b.matches('/').count() == 2 {
        b.push_str("/v1");
    }
    Ok(b)
}

impl Config {
    pub fn load() -> Self {
        let mut c: Config = std::fs::read(path()).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        if c.is_custom_nvidia() {
            let k = key("custom");
            // The old key goes last, so a failure on the way loses nothing.
            if !k.is_empty() && set_key("nvidia", &k).is_ok() {
                c.adopt_nvidia();
                if c.save().is_ok() {
                    let _ = set_key("custom", "");
                }
            }
        }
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
        let base = tidy_base(base, p.local)?;
        let key = key(provider);
        if key.is_empty() && p.sign_in {
            bail!("Sign in to {} in Settings.", p.name);
        }
        if key.is_empty() && !p.local {
            bail!("Add your {} key in Settings.", p.name);
        }
        Ok(Model { provider: provider.into(), wire: p.wire, base, key, name: String::new() })
    }

    pub fn model(&self) -> Result<Model> {
        let mut m = self.endpoint(&self.provider)?;
        m.name = self.models.get(&self.provider).cloned().unwrap_or_default();
        if m.name.is_empty() {
            bail!("Pick a model from the menu at the top.");
        }
        Ok(m)
    }

    /// Whether speech is worked out on this computer. It is as soon as that has been downloaded,
    /// unless the user picked a service.
    pub fn hears_here(&self) -> bool {
        (self.stt_provider.is_empty() || self.stt_provider == crate::local::ID) && crate::local::installed(&self.speech_lang)
    }

    /// Speech services that can be used right now, best first. Picking one in Settings leaves
    /// only that one; otherwise each key that can do it is a backup for the one before.
    pub fn speech(&self) -> Result<Vec<Model>> {
        if self.stt_provider == crate::local::ID {
            bail!("Download speech for this computer under Voice in Settings first.");
        }
        if !self.stt_provider.is_empty() {
            return Ok(vec![self.speaker(&self.stt_provider)?]);
        }
        let able = |id: &&str| preset(id).is_some_and(|p| !p.stt.is_empty()) && !key(id).is_empty();
        let mut ids = vec![self.provider.as_str()];
        ids.extend(["groq", "openai", "google", "mistral", "nvidia"].iter().filter(|i| **i != self.provider));
        let all: Vec<Model> = ids.iter().filter(|i| able(i)).filter_map(|i| self.speaker(i).ok()).collect();
        if all.is_empty() {
            bail!("Voice isn't set up yet. Download speech for this computer, or add a key, under Voice in Settings.");
        }
        Ok(all)
    }

    fn speaker(&self, id: &str) -> Result<Model> {
        let mut m = self.endpoint(id)?;
        m.name = preset(id).map_or("", |p| p.stt).into();
        if !self.stt_provider.is_empty() && !self.stt_model.is_empty() {
            m.name = self.stt_model.clone();
        }
        if m.name.is_empty() {
            bail!("Choose a speech model in Settings.");
        }
        Ok(m)
    }

    /// NVIDIA had to be added as a custom endpoint before it was on the list.
    fn is_custom_nvidia(&self) -> bool {
        self.bases.get("custom").is_some_and(|b| b.contains("integrate.api.nvidia.com"))
    }

    fn adopt_nvidia(&mut self) {
        self.bases.remove("custom");
        if let Some(m) = self.models.remove("custom") {
            self.models.entry("nvidia".into()).or_insert(m);
        }
        for id in [&mut self.provider, &mut self.stt_provider] {
            if id == "custom" {
                *id = "nvidia".into();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nvidia_moves_out_of_the_custom_endpoint() {
        let mut c = Config { provider: "custom".into(), ..Default::default() };
        c.models.insert("custom".into(), "minimaxai/minimax-m3.1-flash".into());
        c.bases.insert("custom".into(), "https://api.example.com/v1".into());
        assert!(!c.is_custom_nvidia());
        c.bases.insert("custom".into(), "https://integrate.api.nvidia.com/v1/chat/completions".into());
        assert!(c.is_custom_nvidia());
        c.adopt_nvidia();
        assert_eq!((c.provider.as_str(), c.models["nvidia"].as_str()), ("nvidia", "minimaxai/minimax-m3.1-flash"));
        assert!(!c.models.contains_key("custom") && !c.bases.contains_key("custom"));
    }

    /// Uses the real key store, so it only runs when asked for.
    #[test]
    #[ignore]
    fn long_secrets_come_back_whole() {
        const N: &str = "skyshot-self-test";
        for len in [2500, 3000, 1000, 999, 5, 0] {
            let v: String = (0..len).map(|i| (b'a' + (i % 26) as u8) as char).collect();
            set_long_secret(N, &v).unwrap();
            assert!(long_secret(N) == v, "{len}");
        }
        assert!((0..5).all(|i| slot(&piece(N, i), |e| e.get_password().is_err()) == Some(true)));
    }

    #[test]
    fn addresses_work_however_they_are_pasted() {
        let t = |s: &str| tidy_base(s, true).unwrap();
        assert_eq!(t(" localhost:11434/ "), "http://localhost:11434/v1");
        assert_eq!(t("192.168.1.9:1234"), "http://192.168.1.9:1234/v1");
        assert_eq!(t("api.example.com/openai/v1/chat/completions"), "https://api.example.com/openai/v1");
        assert_eq!(t("https://api.example.com/v3"), "https://api.example.com/v3");
        assert!(tidy_base("ftp://x", true).is_err());
    }
}
