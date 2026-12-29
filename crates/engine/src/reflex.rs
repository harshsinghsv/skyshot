//! Commands simple enough to need no model at all. Anything ambiguous returns `None`
//! and goes to the model: a wrong instant answer is worse than a right one a second later.

use crate::action::Action;
use crate::apps;

const FILLER: &[&str] = &["hey", "hi", "ok", "okay", "please", "just", "now", "so", "can you", "could you", "would you", "skyshot", "sky shot"];

#[cfg(windows)]
const KEYS: &[(&str, &str)] = &[
    ("copy", "ctrl+c"),
    ("copy that", "ctrl+c"),
    ("paste", "ctrl+v"),
    ("paste it", "ctrl+v"),
    ("undo", "ctrl+z"),
    ("undo that", "ctrl+z"),
    ("redo", "ctrl+y"),
    ("save", "ctrl+s"),
    ("save it", "ctrl+s"),
    ("select all", "ctrl+a"),
    ("new tab", "ctrl+t"),
    ("open a new tab", "ctrl+t"),
    ("open new tab", "ctrl+t"),
    ("close tab", "ctrl+w"),
    ("close this tab", "ctrl+w"),
    ("reopen tab", "ctrl+shift+t"),
    ("next tab", "ctrl+tab"),
    ("previous tab", "ctrl+shift+tab"),
    ("refresh", "f5"),
    ("reload", "f5"),
    ("go back", "alt+left"),
    ("go forward", "alt+right"),
    ("show desktop", "win+d"),
    ("minimize everything", "win+d"),
    ("press enter", "enter"),
    ("press escape", "esc"),
    ("full screen", "f11"),
    ("play", "playpause"),
    ("pause the music", "playpause"),
    ("pause the video", "playpause"),
    ("next song", "nexttrack"),
    ("previous song", "prevtrack"),
    ("mute", "mute"),
    ("unmute", "mute"),
    ("volume up", "volumeup"),
    ("volume down", "volumedown"),
    ("take a screenshot", "win+shift+s"),
];

#[cfg(target_os = "macos")]
const KEYS: &[(&str, &str)] = &[
    ("copy", "cmd+c"),
    ("copy that", "cmd+c"),
    ("paste", "cmd+v"),
    ("paste it", "cmd+v"),
    ("undo", "cmd+z"),
    ("undo that", "cmd+z"),
    ("redo", "cmd+shift+z"),
    ("save", "cmd+s"),
    ("save it", "cmd+s"),
    ("select all", "cmd+a"),
    ("new tab", "cmd+t"),
    ("open a new tab", "cmd+t"),
    ("open new tab", "cmd+t"),
    ("close tab", "cmd+w"),
    ("close this tab", "cmd+w"),
    ("reopen tab", "cmd+shift+t"),
    ("next tab", "ctrl+tab"),
    ("previous tab", "ctrl+shift+tab"),
    ("refresh", "cmd+r"),
    ("reload", "cmd+r"),
    ("go back", "cmd+["),
    ("go forward", "cmd+]"),
    ("press enter", "enter"),
    ("press escape", "esc"),
    ("full screen", "ctrl+cmd+f"),
    ("mute", "mute"),
    ("unmute", "mute"),
    ("volume up", "volumeup"),
    ("volume down", "volumedown"),
    ("take a screenshot", "cmd+shift+4"),
];

#[cfg(target_os = "linux")]
const KEYS: &[(&str, &str)] = &[
    ("copy", "ctrl+c"),
    ("copy that", "ctrl+c"),
    ("paste", "ctrl+v"),
    ("paste it", "ctrl+v"),
    ("undo", "ctrl+z"),
    ("undo that", "ctrl+z"),
    ("redo", "ctrl+y"),
    ("save", "ctrl+s"),
    ("save it", "ctrl+s"),
    ("select all", "ctrl+a"),
    ("new tab", "ctrl+t"),
    ("open a new tab", "ctrl+t"),
    ("open new tab", "ctrl+t"),
    ("close tab", "ctrl+w"),
    ("close this tab", "ctrl+w"),
    ("reopen tab", "ctrl+shift+t"),
    ("next tab", "ctrl+tab"),
    ("previous tab", "ctrl+shift+tab"),
    ("refresh", "f5"),
    ("reload", "f5"),
    ("go back", "alt+left"),
    ("go forward", "alt+right"),
    ("show desktop", "win+d"),
    ("minimize everything", "win+d"),
    ("press enter", "enter"),
    ("press escape", "esc"),
    ("full screen", "f11"),
    ("play", "playpause"),
    ("pause the music", "playpause"),
    ("pause the video", "playpause"),
    ("next song", "nexttrack"),
    ("previous song", "prevtrack"),
    ("mute", "mute"),
    ("unmute", "mute"),
    ("volume up", "volumeup"),
    ("volume down", "volumedown"),
    ("take a screenshot", "printscreen"),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Intent {
    Stop,
    Pause,
    Resume,
    Yes,
    No,
}

fn tidy(text: &str) -> &str {
    let mut t = text.trim().trim_end_matches(['.', '!', '?', ',']).trim();
    'outer: loop {
        for f in FILLER {
            if t.len() > f.len() && t.is_char_boundary(f.len()) && t[..f.len()].eq_ignore_ascii_case(f) {
                let rest = &t[f.len()..];
                if rest.starts_with([' ', ',']) {
                    t = rest.trim_start_matches([' ', ',']);
                    continue 'outer;
                }
            }
        }
        return t;
    }
}

/// What a remark means while a run is in progress. `None` means it's a new instruction.
pub fn intent(text: &str) -> Option<Intent> {
    let t = tidy(text).to_lowercase().replace(',', "");
    let t = t.strip_suffix(" please").unwrap_or(&t);
    Some(match t {
        "stop" | "stop it" | "stop that" | "stop stop" | "cancel" | "cancel that" | "abort" | "halt" | "quit"
        | "enough" | "never mind" | "nevermind" | "forget it" | "ruko" | "ruk jao" | "bas" | "band karo" => Intent::Stop,
        "pause" | "wait" | "hold on" | "one second" | "hang on" | "wait a second" => Intent::Pause,
        "continue" | "resume" | "go on" | "carry on" | "keep going" => Intent::Resume,
        "yes" | "yeah" | "yep" | "sure" | "allow" | "go ahead" | "do it" | "approve" | "haan" | "ha" => Intent::Yes,
        "no" | "nope" | "don't" | "do not" | "deny" | "nahi" => Intent::No,
        _ => return None,
    })
}

/// What to open while the sentence is still being said: "open YouTube and search...". Only once a
/// word after the name shows that the name is complete, and only things that do no harm if the
/// rest turns out differently.
pub fn ahead(text: &str) -> Option<Action> {
    let t = tidy(text);
    let (i, sep) = [", and then ", ", and ", ", then ", " and then ", " and ", " then ", " aur "].iter().filter_map(|s| find_ci(t, s).map(|i| (i, *s))).min_by_key(|(i, _)| *i)?;
    if t[i + sep.len()..].trim().is_empty() {
        return None;
    }
    opens(&t[..i])
}

/// What a request opens, if that is all it does. A search is more than that.
pub fn opens(text: &str) -> Option<Action> {
    let t = tidy(text);
    single(t).filter(|a| match a {
        Action::Open { .. } => true,
        Action::Url { .. } => after(t, &["search ", "google ", "look up "]).is_none(),
        _ => false,
    })
}

pub fn plan(text: &str) -> Option<Vec<Action>> {
    let t = tidy(text);
    if t.is_empty() || t.len() > 160 {
        return None;
    }
    if let Some(a) = single(t) {
        return Some(vec![a]);
    }
    // "open notepad and type hello": instant only if every part is.
    for sep in [" and then ", ", then ", " then ", " and "] {
        if let Some(i) = find_ci(t, sep) {
            let first = single(t[..i].trim())?;
            let mut rest = plan(&t[i + sep.len()..])?;
            // Later steps would race a page that is still loading.
            if matches!(first, Action::Url { .. }) {
                return None;
            }
            rest.insert(0, first);
            return Some(rest);
        }
    }
    None
}

fn find_ci(hay: &str, needle: &str) -> Option<usize> {
    let lower = hay.to_ascii_lowercase();
    lower.find(needle)
}

fn after<'a>(t: &'a str, prefixes: &[&str]) -> Option<&'a str> {
    prefixes
        .iter()
        .find(|p| t.len() > p.len() && t.is_char_boundary(p.len()) && t[..p.len()].eq_ignore_ascii_case(p))
        .map(|p| t[p.len()..].trim())
}

fn compound(s: &str) -> bool {
    let l = format!(" {} ", s.to_lowercase());
    [" and ", " then ", " with ", " from ", " in ", " on ", " that ", " which ", " to ", ","].iter().any(|w| l.contains(w))
}

fn single(t: &str) -> Option<Action> {
    let low = t.to_lowercase();
    if let Some((_, k)) = KEYS.iter().find(|(n, _)| *n == low) {
        return Some(Action::Key { k: k.to_string() });
    }
    if low == "scroll down" || low == "scroll up" {
        return Some(Action::Scroll { dir: Some(low[7..].into()), n: Some(5), e: None, x: None, y: None });
    }
    if let Some(what) = after(t, &["go to ", "visit ", "navigate to ", "open website ", "open the website "]) {
        return apps::site(what).map(|u| Action::Url { u });
    }
    if let Some(q) = after(t, &["search for ", "google ", "search the web for ", "look up "]) {
        return (!compound(q)).then(|| Action::Url { u: apps::search_url(q) });
    }
    if let Some(name) = after(t, &["open up ", "open the ", "open ", "launch ", "start "]) {
        if compound(name) || name.split(' ').count() > 4 {
            return None;
        }
        if apps::resolve(name).is_some() {
            return Some(Action::Open { app: name.into() });
        }
        return apps::site(name).map(|u| Action::Url { u });
    }
    if let Some(text) = after(t, &["type ", "write "]) {
        // Quoted text is literal. Otherwise "write a poem" is a job for the model.
        let quoted = text.len() > 2 && text.starts_with(['"', '“']) && text.ends_with(['"', '”']);
        if quoted {
            return Some(Action::Type { t: text.trim_matches(['"', '“', '”']).into(), name: None, e: None, clear: false, enter: false });
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn simple_things_are_instant() {
        assert_eq!(plan("Hey SkyShot, please open Downloads."), Some(vec![Action::Open { app: "Downloads".into() }]));
        assert_eq!(plan("go to youtube"), Some(vec![Action::Url { u: "https://www.youtube.com".into() }]));
        assert_eq!(plan("Undo that!"), Some(vec![Action::Key { k: if cfg!(target_os = "macos") { "cmd+z" } else { "ctrl+z" }.into() }]));
        assert_eq!(plan("open downloads and type \"Hello There\"").unwrap().len(), 2);
    }

    #[test]
    fn opens_ahead_only_what_is_certain() {
        let youtube = Some(Action::Url { u: "https://www.youtube.com".into() });
        assert_eq!(ahead("Open YouTube and search"), youtube);
        assert_eq!(ahead("please go to youtube, then find"), youtube);
        assert_eq!(ahead("open downloads and"), None, "the rest hasn't begun");
        assert_eq!(ahead("open downloads and find the"), Some(Action::Open { app: "Downloads".into() }).map(|_| Action::Open { app: "downloads".into() }));
        for t in ["open YouTube", "open YouTube music", "don't open YouTube and do", "search for cats and dogs", "google cats and dogs", "undo that and then", "open the email from John and reply", "close this and open YouTube now"] {
            assert_eq!(ahead(t), None, "{t}");
        }
    }

    #[test]
    fn anything_needing_judgment_goes_to_the_model() {
        for t in [
            "open the email from John and reply to him",
            "write a poem about rain",
            "type an apology to my boss",
            "delete all my files in Downloads",
            "go to youtube and play lofi",
            "search for flights to Delhi and pick the cheapest",
            "save the report as a PDF",
            "open the third result",
        ] {
            assert_eq!(plan(t), None, "{t}");
        }
    }

    #[test]
    fn interruptions() {
        assert_eq!(intent("Stop!"), Some(Intent::Stop));
        assert_eq!(intent("okay, wait."), Some(Intent::Pause));
        assert_eq!(intent("Yes, please"), Some(Intent::Yes));
        assert_eq!(intent("no, use the blue one instead"), None);
        assert_eq!(intent("stop at the second page"), None);
    }
}
