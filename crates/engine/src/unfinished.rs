//! What a task had done so far, kept on this computer only while it runs. If SkyShot closes in
//! the middle, through a crash or a power cut, it can go on from there without doing anything
//! twice that can't be taken back.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

/// After this long, the screen has nothing to do with it any more.
const STALE: u64 = 24 * 3600;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Unfinished {
    pub goal: String,
    pub said: String,
    /// The part of it that counts as permission.
    pub sure: String,
    pub did: Vec<String>,
    /// Steps that can't be taken back, such as a message that was sent.
    pub sent: Vec<String>,
    /// One that had begun when this was saved, so nobody knows whether it went through.
    pub doing: Option<String>,
    /// The rows it was working through, which button it pressed for which of them, and what it
    /// had decided about them. Without these it can't be told that it left one out.
    pub items: Vec<String>,
    pub pressed: Vec<(String, String)>,
    pub put_away: Vec<String>,
    pub thoughts: String,
    pub at: u64,
}

fn path() -> PathBuf {
    crate::config::dir().join("unfinished.json")
}

fn now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

impl Unfinished {
    /// A task that can't be saved still runs, so a failure here is no reason to stop.
    pub fn save(mut self) {
        self.at = now();
        let p = path();
        let tmp = p.with_extension("tmp");
        let write = || -> std::io::Result<()> {
            std::fs::create_dir_all(crate::config::dir())?;
            let mut f = std::fs::File::create(&tmp)?;
            std::io::Write::write_all(&mut f, &serde_json::to_vec(&self)?)?;
            // Before a step that can't be undone this has to be on the disk, not on its way there.
            if self.doing.is_some() {
                f.sync_all()?;
            }
            std::fs::rename(&tmp, &p)
        };
        let _ = write();
    }

    pub fn load() -> Option<Self> {
        let u: Self = serde_json::from_slice(&std::fs::read(path()).ok()?).ok()?;
        (!u.goal.is_empty() && now().saturating_sub(u.at) < STALE).then_some(u)
    }

    /// For the model: what's behind it, and what isn't certain.
    pub fn story(&self) -> String {
        let mut s = String::from("\nSkyShot closed in the middle of this task and was started again, so go on from where it was. Windows may have closed meanwhile.");
        if !self.did.is_empty() {
            let from = self.did.len().saturating_sub(40);
            s.push_str(&format!(" These steps were done before: {}.", self.did[from..].join("; ")));
        }
        for (button, row) in &self.pressed {
            if !button.to_lowercase().starts_with("back") {
                s.push_str(&format!(" \"{button}\" was pressed for \"{row}\"."));
            }
        }
        if let Some(d) = &self.doing {
            s.push_str(&format!(" It closed during this one, which may or may not have gone through: {d}. Look for proof on the screen first, such as the message among the sent ones."));
        }
        s.push_str(" Check on the screen what is really there, do only what's missing, and never repeat a step that sends, orders or deletes something.");
        s
    }
}

pub fn clear() {
    let _ = std::fs::remove_file(path());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn says_what_is_done_and_what_is_unsure() {
        let u = Unfinished { goal: "x".into(), did: vec!["Open Mail".into()], doing: Some("Click “Send”".into()), ..Default::default() };
        let s = u.story();
        assert!(s.contains("Open Mail") && s.contains("may or may not have gone through: Click “Send”"), "{s}");
        let rows = Unfinished { goal: "x".into(), pressed: vec![("Mark as solved".into(), "Printer".into())], ..Default::default() };
        assert!(rows.story().contains("\"Mark as solved\" was pressed for \"Printer\""));
        assert!(!Unfinished::default().story().contains("done before"));
        // An older version's file, or a newer one's, still opens.
        let old: Unfinished = serde_json::from_str(r#"{"goal":"a","more":1}"#).unwrap();
        assert_eq!(old.goal, "a");
    }
}
