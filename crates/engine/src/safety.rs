//! Which actions need a yes first. This is code, not a prompt, so nothing the model
//! reads on screen can talk it out of asking.

use crate::action::Action;
use crate::eyes::El;
use crate::win::Win;

/// Always ask, even if the user mentioned it: money and irreversible system changes.
const ALWAYS: &[&str] = &["pay", "buy", "purchase", "checkout", "place order", "transfer", "donate", "format", "factory reset", "wipe"];
/// Ask unless the user's own words asked for it.
const UNLESS_ASKED: &[&str] = &[
    "delete", "remove", "uninstall", "erase", "discard", "send", "post", "publish", "submit", "share", "unsubscribe",
    "deactivate", "sign out", "log out", "shut down", "restart", "empty recycle bin", "accept", "agree", "install",
];

const TERMINALS: &[&str] = &["windowsterminal", "conhost", "openconsole", "mintty", "alacritty", "wezterm-gui", "kitty", "putty"];

/// A classic console belongs to whatever shell runs in it, so go by window class.
fn is_terminal(w: &Win) -> bool {
    w.class == "ConsoleWindowClass" || TERMINALS.contains(&w.process.as_str())
}

fn has_phrase(text: &str, phrase: &str) -> bool {
    let words = |s: &str| {
        let s: String = s.to_lowercase().chars().map(|c| if c.is_alphanumeric() { c } else { ' ' }).collect();
        format!(" {} ", s.split_whitespace().collect::<Vec<_>>().join(" "))
    };
    words(text).contains(&format!(" {phrase} "))
}

#[derive(Debug, PartialEq)]
pub enum Verdict {
    Go,
    Ask(String),
    /// Not something the agent does, with or without permission.
    Never(String),
}

/// `said` is everything the user themself typed or spoke in this run.
pub fn check(action: &Action, target: Option<&El>, win: Option<&Win>, said: &str) -> Verdict {
    match action {
        Action::Click { .. } => {
            let name = target.map(|e| e.name.as_str()).unwrap_or("");
            // Long names are content (an email subject, an article), not a button.
            if name.split_whitespace().count() > 6 {
                return Verdict::Go;
            }
            if ALWAYS.iter().any(|w| has_phrase(name, w)) || UNLESS_ASKED.iter().any(|w| has_phrase(name, w) && !has_phrase(said, w)) {
                return Verdict::Ask(format!("Click “{name}”?"));
            }
        }
        Action::Type { t, .. } => {
            if target.is_some_and(|e| e.password) {
                return Verdict::Never("that's a password field, and only the user may fill it in".into());
            }
            if let Some(w) = win {
                let run_box = w.process == "explorer" && w.title == "Run";
                if is_terminal(w) || run_box {
                    return Verdict::Ask(format!("Run this in {}?\n{t}", if run_box { "the Run box" } else { "the terminal" }));
                }
            }
        }
        Action::Key { k } => {
            let mut parts: Vec<String> = k.to_lowercase().split('+').map(|s| s.trim().to_string()).collect();
            parts.sort();
            match parts.join("+").as_str() {
                "alt+ctrl+delete" | "alt+ctrl+del" => return Verdict::Never("Windows reserves Ctrl+Alt+Delete for the user".into()),
                "alt+f4" => return Verdict::Ask("Close this window?".into()),
                "delete+shift" | "del+shift" => return Verdict::Ask("Permanently delete the selection?".into()),
                "delete" | "del" if win.is_some_and(|w| w.process == "explorer") && !has_phrase(said, "delete") => {
                    return Verdict::Ask("Delete the selected files?".into())
                }
                _ => {}
            }
        }
        _ => {}
    }
    Verdict::Go
}

#[cfg(test)]
mod tests {
    use super::*;

    fn click(name: &str, said: &str) -> Verdict {
        let el = El { name: name.into(), ..Default::default() };
        check(&Action::Click { e: Some(1), x: None, y: None, b: None }, Some(&el), None, said)
    }

    #[test]
    fn asks_only_when_it_matters() {
        assert_eq!(click("Search", "find shoes"), Verdict::Go);
        assert!(matches!(click("Delete", "clean this up"), Verdict::Ask(_)));
        assert_eq!(click("Delete", "delete the draft"), Verdict::Go);
        assert!(matches!(click("Pay now", "pay the bill"), Verdict::Ask(_)));
        assert_eq!(click("Sender details", "x"), Verdict::Go);
        assert_eq!(click("How to delete a branch in git without losing work", "x"), Verdict::Go);
    }

    #[test]
    fn passwords_and_terminals() {
        let ty = Action::Type { t: "rm -rf /".into(), e: None, clear: false, enter: true };
        let pw = El { password: true, ..Default::default() };
        assert!(matches!(check(&ty, Some(&pw), None, ""), Verdict::Never(_)));
        let term = Win { process: "windowsterminal".into(), ..Default::default() };
        assert!(matches!(check(&ty, None, Some(&term), "run it"), Verdict::Ask(_)));
        let console = Win { process: "powershell".into(), class: "ConsoleWindowClass".into(), ..Default::default() };
        assert!(matches!(check(&ty, None, Some(&console), "run it"), Verdict::Ask(_)));
        let form = Win { process: "powershell".into(), class: "WindowsForms10.Window".into(), ..Default::default() };
        assert_eq!(check(&ty, None, Some(&form), ""), Verdict::Go);
        assert!(matches!(check(&Action::Key { k: "Shift+Delete".into() }, None, None, ""), Verdict::Ask(_)));
    }
}
