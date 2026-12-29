//! Which actions need a yes first. This is code, not a prompt, so nothing the model
//! reads on screen can talk it out of asking.

use crate::action::Action;
use crate::eyes::El;
use crate::win::Win;

/// Always ask, even if the user mentioned it: money and irreversible system changes.
const ALWAYS: &[&str] = &[
    "pay", "buy", "purchase", "checkout", "check out", "place order", "place your order", "order now", "make payment",
    "submit payment", "confirm payment", "complete payment", "confirm order", "complete order", "subscribe", "transfer",
    "send money", "withdraw", "donate", "factory reset", "reset this pc", "wipe",
    // Spanish, Portuguese, French, German, Italian
    "pagar", "comprar", "transferir", "donar", "payer", "acheter", "commander", "virement", "bezahlen", "kaufen",
    "jetzt kaufen", "überweisen", "paga", "acquista", "compra", "bonifico",
    // Russian, Turkish, Hindi, Arabic
    "оплатить", "купить", "перевести", "öde", "satın al", "भुगतान", "खरीदें", "ادفع", "شراء", "دفع",
    // Chinese, Japanese, Korean
    "支付", "付款", "购买", "購買", "转账", "轉帳", "下单", "支払", "購入", "注文を確定", "振込", "결제", "구매", "송금",
];

/// Ask unless the user's own words asked for it. Each row is one meaning, so "delete it"
/// covers a button that says "Löschen".
const UNLESS_ASKED: &[&[&str]] = &[
    &[
        "delete", "erase", "remove", "eliminar", "borrar", "excluir", "apagar", "remover", "supprimer", "effacer", "löschen",
        "entfernen", "elimina", "cancella", "удалить", "sil", "kaldır", "हटाएं", "हटाएँ", "मिटाएं", "hatao", "delete karo", "حذف",
        "删除", "刪除", "移除", "削除", "삭제", "제거",
    ],
    &["uninstall", "desinstalar", "désinstaller", "deinstallieren", "disinstalla", "卸载", "アンインストール"],
    &["discard", "don't save", "descartar", "verwerfen", "nicht speichern", "ne pas enregistrer", "放弃", "不保存", "保存しない", "저장 안 함"],
    &[
        "send", "reply all", "enviar", "envoyer", "senden", "invia", "отправить", "gönder", "भेजें", "bhejo", "إرسال", "发送", "傳送", "送信", "보내기",
        "전송",
    ],
    &["post", "publish", "tweet", "publicar", "publier", "veröffentlichen", "pubblica", "опубликовать", "发布", "發佈", "投稿", "公開", "게시"],
    &["submit", "soumettre", "absenden", "einreichen", "提交", "提出", "제출"],
    &["share", "compartir", "compartilhar", "partager", "teilen", "condividi", "分享", "共有", "공유"],
    &["unsubscribe"],
    &["deactivate", "close account"],
    &["sign out", "log out", "logout"],
    &["shut down", "restart", "herunterfahren", "neu starten", "关机", "重启", "シャットダウン", "再起動"],
    &["empty recycle bin", "empty trash", "清空回收站"],
    &["accept", "agree", "aceptar", "accepter", "akzeptieren", "同意", "同意する", "동의"],
    &["install", "instalar", "installer", "installieren", "安装", "インストール", "설치"],
];

/// Fields that take money or identity details. The user has to see what goes in.
const SENSITIVE: &[&str] = &[
    "card number", "credit card", "debit card", "cvv", "cvc", "security code", "expiry date", "iban", "account number",
    "routing number", "sort code", "ssn", "social security", "passport number", "aadhaar", "pan number", "otp", "one time code",
    "verification code", "authentication code", "recovery phrase", "seed phrase", "private key", "recovery code", "upi pin",
];

/// By program name, on every system.
const TERMINALS: &[&str] = &[
    "windowsterminal", "conhost", "openconsole", "mintty", "putty", "alacritty", "wezterm", "wezterm-gui", "kitty", "ghostty", "warp",
    "terminal", "iterm2", "iterm", "hyper", "tabby", "gnome-terminal-server", "gnome-terminal", "kgx", "ptyxis", "konsole", "xterm", "uxterm",
    "xfce4-terminal", "mate-terminal", "lxterminal", "qterminal", "tilix", "terminator", "foot", "st", "urxvt",
];

const FILE_MANAGERS: &[&str] = &["explorer", "finder", "nautilus", "org.gnome.nautilus", "dolphin", "thunar", "nemo", "caja", "pcmanfm", "pcmanfm-qt"];

pub fn is_file_manager(w: &Win) -> bool {
    FILE_MANAGERS.contains(&w.process.as_str()) || FILE_MANAGERS.contains(&w.class.to_lowercase().as_str())
}

/// A classic console belongs to whatever shell runs in it, and Terminator to Python, so the
/// window class counts too.
fn is_terminal(w: &Win) -> bool {
    w.class == "ConsoleWindowClass" || TERMINALS.contains(&w.process.as_str()) || TERMINALS.contains(&w.class.to_lowercase().as_str())
}

fn has_phrase(text: &str, phrase: &str) -> bool {
    // Chinese, Japanese and Korean don't put spaces between a word and its neighbours.
    if phrase.chars().any(|c| c >= '\u{1100}') {
        return text.contains(phrase);
    }
    let words = |s: &str| {
        let mut out = String::from(" ");
        let mut last = ' ';
        for c in s.chars() {
            // "deleteAll" is two words.
            if last.is_lowercase() && c.is_uppercase() {
                out.push(' ');
            }
            // Vowel signs in Hindi and Arabic belong to the word but don't count as letters.
            let part = c.is_alphanumeric() || matches!(c, '\u{300}'..='\u{36f}' | '\u{64b}'..='\u{65f}' | '\u{900}'..='\u{dff}');
            if part {
                out.extend(c.to_lowercase());
            } else if !matches!(c, '\'' | '’') {
                out.push(' ');
            }
            last = c;
        }
        format!(" {} ", out.split_whitespace().collect::<Vec<_>>().join(" "))
    };
    words(text).contains(&words(phrase))
}

/// Whether pressing something with this name needs a yes.
fn risky(name: &str, said: &str) -> bool {
    // Long names are content (an email subject, an article), not a button.
    if name.split_whitespace().count() > 6 || name.chars().count() > 60 {
        return false;
    }
    ALWAYS.iter().any(|w| has_phrase(name, w))
        || UNLESS_ASKED.iter().any(|row| row.iter().any(|w| has_phrase(name, w)) && !row.iter().any(|w| has_phrase(said, w)))
}

/// Text for the approval question. Characters that hide or reorder what follows are shown.
fn plain(t: &str) -> String {
    t.chars()
        .flat_map(|c| match c {
            '\n' => vec![c],
            c if c.is_control() || matches!(c, '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{2069}' | '\u{feff}') => {
                format!("[U+{:04X}]", c as u32).chars().collect()
            }
            c => vec![c],
        })
        .collect()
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
            let format_disk = win.is_some_and(is_file_manager) && has_phrase(name, "format");
            if format_disk || risky(name, said) {
                return Verdict::Ask(format!("Click “{}”?", plain(name)));
            }
        }
        Action::Type { t, .. } => {
            if target.is_some_and(|e| e.password) {
                return Verdict::Never("that's a password field, and only the user may fill it in".into());
            }
            if let Some(w) = win {
                let run_box = w.process == "explorer" && w.title == "Run" || matches!(w.process.as_str(), "krunner" | "xfrun4" | "gmrun");
                if is_terminal(w) || run_box {
                    return Verdict::Ask(format!("Run this in {}?\n{}", if run_box { "the Run box" } else { "the terminal" }, plain(t)));
                }
            }
            if let Some(e) = target.filter(|e| SENSITIVE.iter().any(|w| has_phrase(&e.name, w))) {
                return Verdict::Ask(format!("Type “{}” into “{}”?", plain(t), plain(&e.name)));
            }
        }
        Action::Key { k } => {
            let mut parts: Vec<String> = k.to_lowercase().split('+').map(|s| s.trim().to_string()).collect();
            parts.sort();
            match parts.join("+").as_str() {
                "alt+ctrl+delete" | "alt+ctrl+del" => return Verdict::Never("Ctrl+Alt+Delete is reserved for the user".into()),
                "alt+f4" | "cmd+q" => return Verdict::Ask("Close this window?".into()),
                "delete+shift" | "del+shift" => return Verdict::Ask("Permanently delete the selection?".into()),
                "backspace+cmd+shift" => return Verdict::Ask("Empty the Trash?".into()),
                "delete" | "del" | "backspace+cmd" if win.is_some_and(is_file_manager) && !has_phrase(said, "delete") => {
                    return Verdict::Ask("Delete the selected files?".into())
                }
                // Pressing the button that has the focus is the same as clicking it.
                "enter" | "return" | "space" => {
                    if let Some(e) = target.filter(|e| e.kind == "Button" && risky(&e.name, said)) {
                        return Verdict::Ask(format!("Press “{}”?", plain(&e.name)));
                    }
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
        check(&Action::Click { name: None, e: Some(1), x: None, y: None, b: None }, Some(&el), None, said)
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
        let ty = Action::Type { t: "rm -rf /".into(), name: None, e: None, clear: false, enter: true };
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

    #[test]
    fn works_in_other_languages() {
        for name in ["Eliminar", "Löschen", "删除", "ファイルを削除", "전송", "हटाएं", "Удалить"] {
            assert!(matches!(click(name, "tidy this up"), Verdict::Ask(_)), "{name}");
        }
        assert_eq!(click("Löschen", "delete the draft"), Verdict::Go);
        assert_eq!(click("Supprimer", "supprimer le brouillon"), Verdict::Go);
        for name in ["भेजने वाला", "Settings", "Silent mode", "搜索"] {
            assert_eq!(click(name, "x"), Verdict::Go, "{name}");
        }
    }

    #[test]
    fn sees_through_odd_names() {
        assert!(matches!(click("btnDeleteAll", "x"), Verdict::Ask(_)));
        assert!(matches!(click("Don’t Save", "close it"), Verdict::Ask(_)));
        assert!(matches!(click("Make payment", "pay my bill"), Verdict::Ask(_)));
        assert_eq!(click("Payment methods", "x"), Verdict::Go);
        assert_eq!(click("Format", "make it bold"), Verdict::Go);
    }

    #[test]
    fn keys_fields_and_hidden_characters() {
        let el = |kind: &str, name: &str| El { kind: kind.into(), name: name.into(), ..Default::default() };
        let enter = Action::Key { k: "Enter".into() };
        assert!(matches!(check(&enter, Some(&el("Button", "Delete")), None, ""), Verdict::Ask(_)));
        assert_eq!(check(&enter, Some(&el("Edit", "Search or enter web address")), None, ""), Verdict::Go);
        let ty = |t: &str| Action::Type { t: t.into(), name: None, e: None, clear: false, enter: false };
        assert!(matches!(check(&ty("4242"), Some(&el("Edit", "Card number")), None, "buy it"), Verdict::Ask(_)));
        assert_eq!(check(&ty("110001"), Some(&el("Edit", "Pin code")), None, ""), Verdict::Go);
        let term = Win { process: "windowsterminal".into(), ..Default::default() };
        let Verdict::Ask(q) = check(&ty("dir\rdel x\u{202e}"), None, Some(&term), "") else { panic!() };
        assert!(q.contains("dir[U+000D]del x[U+202E]"), "{q}");
    }
}
