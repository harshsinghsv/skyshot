//! Opens any installed app or web page by name, without touching the Start menu.

use std::os::windows::process::CommandExt;
use std::process::Command;
use std::sync::OnceLock;

use parking_lot::RwLock;
use windows::core::{w, HSTRING, PCWSTR};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

const ALIASES: &[(&str, &str)] = &[
    ("chrome", "google chrome"),
    ("edge", "microsoft edge"),
    ("vscode", "visual studio code"),
    ("vs code", "visual studio code"),
    ("code", "visual studio code"),
    ("files", "file explorer"),
    ("explorer", "file explorer"),
    ("my files", "file explorer"),
    ("calc", "calculator"),
    ("cmd", "command prompt"),
    ("word", "microsoft word"),
    ("excel", "microsoft excel"),
    ("powerpoint", "microsoft powerpoint"),
];

const BUILT_IN: &[(&str, &str)] = &[
    ("notepad", "notepad.exe"),
    ("calculator", "calc.exe"),
    ("paint", "mspaint.exe"),
    ("file explorer", "explorer.exe"),
    ("settings", "ms-settings:"),
    ("task manager", "taskmgr.exe"),
    ("command prompt", "cmd.exe"),
    ("terminal", "wt.exe"),
];

const SITES: &[(&str, &str)] = &[
    ("youtube", "https://www.youtube.com"),
    ("google", "https://www.google.com"),
    ("gmail", "https://mail.google.com"),
    ("google maps", "https://maps.google.com"),
    ("google drive", "https://drive.google.com"),
    ("google docs", "https://docs.google.com"),
    ("google calendar", "https://calendar.google.com"),
    ("github", "https://github.com"),
    ("reddit", "https://www.reddit.com"),
    ("twitter", "https://x.com"),
    ("x", "https://x.com"),
    ("chatgpt", "https://chatgpt.com"),
    ("claude", "https://claude.ai"),
    ("gemini", "https://gemini.google.com"),
    ("wikipedia", "https://www.wikipedia.org"),
    ("linkedin", "https://www.linkedin.com"),
    ("instagram", "https://www.instagram.com"),
    ("facebook", "https://www.facebook.com"),
    ("whatsapp web", "https://web.whatsapp.com"),
    ("amazon", "https://www.amazon.com"),
    ("netflix", "https://www.netflix.com"),
    ("stack overflow", "https://stackoverflow.com"),
    ("hacker news", "https://news.ycombinator.com"),
];

/// (lower-case display name, AppUserModelID)
fn index() -> &'static RwLock<Vec<(String, String)>> {
    static I: OnceLock<RwLock<Vec<(String, String)>>> = OnceLock::new();
    I.get_or_init(Default::default)
}

/// Reads the list of installed apps. Takes about a second, so it runs once in the background.
pub fn load_index() {
    let out = Command::new("powershell.exe")
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            "[Console]::OutputEncoding=[Text.Encoding]::UTF8; Get-StartApps | ForEach-Object { $_.Name + \"`t\" + $_.AppID }",
        ])
        .creation_flags(CREATE_NO_WINDOW)
        .output();
    if let Ok(o) = out {
        let list: Vec<_> = String::from_utf8_lossy(&o.stdout)
            .lines()
            .filter_map(|l| l.split_once('\t'))
            .map(|(n, id)| (n.trim().to_lowercase(), id.trim().to_string()))
            .filter(|(n, id)| !n.is_empty() && !id.starts_with("http"))
            .collect();
        *index().write() = list;
    }
}

fn shell_open(target: &str, args: Option<&str>) -> bool {
    let t = HSTRING::from(target);
    let a = args.map(HSTRING::from);
    let r = unsafe {
        ShellExecuteW(
            None,
            w!("open"),
            &t,
            a.as_ref().map_or(PCWSTR::null(), |s| PCWSTR(s.as_ptr())),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        )
    };
    r.0 as isize > 32
}

fn canonical(name: &str) -> String {
    let n = name.trim().trim_matches('"').to_lowercase();
    let n = n.strip_suffix(" app").unwrap_or(&n).trim().to_string();
    ALIASES.iter().find(|(a, _)| *a == n).map_or(n, |(_, t)| t.to_string())
}

/// Best match, or `None` rather than a guess: opening the wrong app is worse than asking.
fn best<'a>(name: &str, list: &'a [(String, String)]) -> Option<&'a (String, String)> {
    if name.len() < 2 {
        return None;
    }
    if let Some(hit) = list.iter().find(|(n, _)| n == name) {
        return Some(hit);
    }
    let noise = |n: &str| n.contains("uninstall") || n.contains("help") || n.contains("documentation");
    list.iter()
        .filter(|(n, _)| !noise(n))
        .filter(|(n, _)| {
            n.starts_with(&format!("{name} "))
                || n.ends_with(&format!(" {name}"))
                || name.split(' ').all(|w| n.split([' ', '-']).any(|x| x == w))
        })
        .min_by_key(|(n, _)| n.len())
}

pub enum Target {
    App(String),
    BuiltIn(&'static str),
}

pub fn resolve(name: &str) -> Option<Target> {
    let name = canonical(name);
    if let Some((_, id)) = best(&name, &index().read()) {
        return Some(Target::App(id.clone()));
    }
    BUILT_IN.iter().find(|(n, _)| *n == name).map(|(_, t)| Target::BuiltIn(t))
}

pub fn open(name: &str) -> Result<(), String> {
    let ok = match resolve(name) {
        Some(Target::App(id)) => shell_open(&format!("shell:AppsFolder\\{id}"), None),
        Some(Target::BuiltIn(t)) => shell_open(t, None),
        None => return Err(format!("no installed app is called \"{name}\"")),
    };
    if ok { Ok(()) } else { Err(format!("Windows couldn't start \"{name}\"")) }
}

pub fn site(name: &str) -> Option<String> {
    let n = name.trim().trim_end_matches(['.', '!', '?']).to_lowercase();
    if let Some((_, u)) = SITES.iter().find(|(s, _)| *s == n) {
        return Some(u.to_string());
    }
    let host = n.split('/').next().unwrap_or("").trim_start_matches("https:").trim_start_matches("http:");
    let tld = host.rsplit('.').next().unwrap_or("");
    let looks_like_url = !n.contains(' ') && host.contains('.') && tld.len() >= 2 && tld.chars().all(|c| c.is_ascii_alphabetic());
    // "notes.txt" is a file, not a site.
    let file = matches!(tld, "txt" | "pdf" | "docx" | "xlsx" | "pptx" | "png" | "jpg" | "exe" | "zip" | "md" | "csv" | "mp4" | "mp3");
    (looks_like_url && !file || n.starts_with("http://") || n.starts_with("https://")).then(|| normalize_url(name.trim()))
}

fn normalize_url(u: &str) -> String {
    if u.starts_with("http://") || u.starts_with("https://") { u.to_string() } else { format!("https://{u}") }
}

pub fn is_browser(process: &str) -> bool {
    matches!(process, "chrome" | "msedge" | "firefox" | "brave" | "opera" | "vivaldi" | "arc" | "zen")
}

/// Opens in the browser the user is already looking at, else their default one.
pub fn open_url(url: &str, browser: Option<&str>) -> Result<(), String> {
    let url = normalize_url(url.trim());
    if url.contains(['"', ' ', '\n']) || url.len() < 11 {
        return Err("that isn't a valid web address".into());
    }
    let ok = match browser {
        Some(exe) => shell_open(exe, Some(&format!("\"{url}\""))),
        None => shell_open(&url, None),
    };
    if ok { Ok(()) } else { Err(format!("couldn't open {url}")) }
}

pub fn search_url(q: &str) -> String {
    let enc: String = q
        .bytes()
        .map(|b| match b {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'_' | b'.' => (b as char).to_string(),
            b' ' => "+".into(),
            _ => format!("%{b:02X}"),
        })
        .collect();
    format!("https://www.google.com/search?q={enc}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_apps_without_wild_guesses() {
        let l: Vec<(String, String)> = ["google chrome", "visual studio code", "visual studio installer", "uninstall steam", "steam", "snipping tool"]
            .iter().map(|n| (n.to_string(), n.to_string())).collect();
        assert_eq!(best(&canonical("Chrome"), &l).unwrap().0, "google chrome");
        assert_eq!(best(&canonical("vs code"), &l).unwrap().0, "visual studio code");
        assert_eq!(best("steam", &l).unwrap().0, "steam");
        assert_eq!(best("snipping", &l).unwrap().0, "snipping tool");
        assert!(best("the email from john", &l).is_none());
        assert!(best("tea", &l).is_none());
    }

    #[test]
    fn sites() {
        assert_eq!(site("YouTube").unwrap(), "https://www.youtube.com");
        assert_eq!(site("example.org/a").unwrap(), "https://example.org/a");
        assert!(site("notes.txt").is_none());
        assert!(site("my homework").is_none());
        assert_eq!(search_url("a&b c"), "https://www.google.com/search?q=a%26b+c");
    }
}
