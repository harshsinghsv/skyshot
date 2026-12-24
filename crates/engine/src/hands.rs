//! Real mouse and keyboard input. Every step checks the gate, so a new instruction,
//! a stop, or the user's own hand on the mouse lands within a few milliseconds.

use windows::Win32::UI::Input::KeyboardAndMouse::*;

use crate::gate::{Gate, Halt};
use crate::win::virtual_screen;

pub struct Hands<'a> {
    pub gate: &'a Gate,
    pub epoch: u64,
}

#[derive(Debug)]
pub enum HandError {
    Halt(Halt),
    Bad(String),
}

impl From<Halt> for HandError {
    fn from(h: Halt) -> Self {
        HandError::Halt(h)
    }
}

type R = Result<(), HandError>;

fn send(inputs: &[INPUT]) -> R {
    let n = unsafe { SendInput(inputs, std::mem::size_of::<INPUT>() as i32) };
    if n as usize == inputs.len() {
        Ok(())
    } else {
        Err(HandError::Bad("Windows blocked the input (secure or elevated window)".into()))
    }
}

fn mouse(x: i32, y: i32, flags: MOUSE_EVENT_FLAGS, data: i32) -> INPUT {
    let v = virtual_screen();
    let nx = ((x - v.x) as f64 * 65535.0 / (v.w - 1).max(1) as f64).round() as i32;
    let ny = ((y - v.y) as f64 * 65535.0 / (v.h - 1).max(1) as f64).round() as i32;
    INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT {
                dx: nx,
                dy: ny,
                mouseData: data as u32,
                dwFlags: flags | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    }
}

fn key(vk: VIRTUAL_KEY, up: bool) -> INPUT {
    let mut f = KEYBD_EVENT_FLAGS(0);
    if up {
        f |= KEYEVENTF_KEYUP;
    }
    if matches!(
        vk,
        VK_LEFT | VK_RIGHT | VK_UP | VK_DOWN | VK_HOME | VK_END | VK_PRIOR | VK_NEXT | VK_DELETE | VK_INSERT | VK_LWIN | VK_APPS
    ) {
        f |= KEYEVENTF_EXTENDEDKEY;
    }
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: vk, wScan: 0, dwFlags: f, time: 0, dwExtraInfo: 0 } },
    }
}

fn unicode(unit: u16, up: bool) -> INPUT {
    let f = if up { KEYEVENTF_UNICODE | KEYEVENTF_KEYUP } else { KEYEVENTF_UNICODE };
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: VIRTUAL_KEY(0), wScan: unit, dwFlags: f, time: 0, dwExtraInfo: 0 } },
    }
}

impl Hands<'_> {
    fn nap(&self, ms: u64) -> R {
        Ok(self.gate.sleep(ms, self.epoch)?)
    }

    pub fn click(&self, x: i32, y: i32, button: &str) -> R {
        self.gate.check(self.epoch)?;
        send(&[mouse(x, y, MOUSEEVENTF_MOVE, 0)])?;
        self.nap(10)?;
        let (down, up) = if button == "right" {
            (MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP)
        } else {
            (MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP)
        };
        for i in 0..if button == "double" { 2 } else { 1 } {
            if i > 0 {
                std::thread::sleep(std::time::Duration::from_millis(40));
            }
            send(&[mouse(x, y, down, 0)])?;
            // Always release, even if an interrupt lands here.
            std::thread::sleep(std::time::Duration::from_millis(12));
            send(&[mouse(x, y, up, 0)])?;
        }
        Ok(())
    }

    pub fn drag(&self, from: (i32, i32), to: (i32, i32)) -> R {
        self.gate.check(self.epoch)?;
        send(&[mouse(from.0, from.1, MOUSEEVENTF_MOVE, 0)])?;
        self.nap(15)?;
        send(&[mouse(from.0, from.1, MOUSEEVENTF_LEFTDOWN, 0)])?;
        let mut at = from;
        let mut result = Ok(());
        for i in 1..=14 {
            result = self.nap(8);
            if result.is_err() {
                break;
            }
            at = (from.0 + (to.0 - from.0) * i / 14, from.1 + (to.1 - from.1) * i / 14);
            send(&[mouse(at.0, at.1, MOUSEEVENTF_MOVE, 0)])?;
        }
        send(&[mouse(at.0, at.1, MOUSEEVENTF_LEFTUP, 0)])?;
        result
    }

    /// Positive notches scroll down or right.
    pub fn scroll(&self, at: Option<(i32, i32)>, notches: i32, horizontal: bool) -> R {
        self.gate.check(self.epoch)?;
        if let Some((x, y)) = at {
            send(&[mouse(x, y, MOUSEEVENTF_MOVE, 0)])?;
            self.nap(8)?;
        }
        let step = if horizontal { 120 * notches.signum() } else { -120 * notches.signum() };
        let flag = if horizontal { MOUSEEVENTF_HWHEEL } else { MOUSEEVENTF_WHEEL };
        for _ in 0..notches.abs() {
            let mut i = mouse(0, 0, flag, step);
            i.Anonymous.mi.dwFlags = flag;
            send(&[i])?;
            self.nap(6)?;
        }
        Ok(())
    }

    pub fn type_text(&self, text: &str) -> R {
        let units: Vec<char> = text.replace("\r\n", "\n").chars().collect();
        for chunk in units.chunks(16) {
            self.gate.check(self.epoch)?;
            let mut batch = Vec::with_capacity(34);
            for &c in chunk {
                match c {
                    '\n' => batch.extend([key(VK_RETURN, false), key(VK_RETURN, true)]),
                    '\t' => batch.extend([key(VK_TAB, false), key(VK_TAB, true)]),
                    c => {
                        let mut b = [0u16; 2];
                        for u in c.encode_utf16(&mut b) {
                            batch.extend([unicode(*u, false), unicode(*u, true)]);
                        }
                    }
                }
            }
            send(&batch)?;
            self.nap(6)?;
        }
        Ok(())
    }

    pub fn press(&self, combo: &str) -> R {
        self.gate.check(self.epoch)?;
        let keys = parse_combo(combo).map_err(HandError::Bad)?;
        let down: Vec<INPUT> = keys.iter().map(|k| key(*k, false)).collect();
        let up: Vec<INPUT> = keys.iter().rev().map(|k| key(*k, true)).collect();
        let r = send(&down);
        std::thread::sleep(std::time::Duration::from_millis(12));
        send(&up)?;
        r
    }
}

pub fn parse_combo(combo: &str) -> Result<Vec<VIRTUAL_KEY>, String> {
    let c = combo.trim().to_lowercase();
    if c.is_empty() {
        return Err("empty key".into());
    }
    // "ctrl++" means Ctrl and the plus key.
    let (body, plus) = match c.strip_suffix("++") {
        Some(b) => (b.to_string(), true),
        None if c == "+" => (String::new(), true),
        None => (c.clone(), false),
    };
    let mut keys = Vec::new();
    for part in body.split('+').map(str::trim).filter(|p| !p.is_empty()) {
        keys.push(parse_key(part)?);
    }
    if plus {
        keys.push(VK_OEM_PLUS);
    }
    Ok(keys)
}

fn parse_key(k: &str) -> Result<VIRTUAL_KEY, String> {
    Ok(match k {
        "ctrl" | "control" => VK_CONTROL,
        "alt" => VK_MENU,
        "shift" => VK_SHIFT,
        "win" | "windows" | "super" | "meta" | "cmd" => VK_LWIN,
        "enter" | "return" => VK_RETURN,
        "esc" | "escape" => VK_ESCAPE,
        "tab" => VK_TAB,
        "space" => VK_SPACE,
        "backspace" => VK_BACK,
        "delete" | "del" => VK_DELETE,
        "insert" | "ins" => VK_INSERT,
        "up" => VK_UP,
        "down" => VK_DOWN,
        "left" => VK_LEFT,
        "right" => VK_RIGHT,
        "home" => VK_HOME,
        "end" => VK_END,
        "pageup" | "pgup" => VK_PRIOR,
        "pagedown" | "pgdn" => VK_NEXT,
        "menu" | "apps" => VK_APPS,
        "volumeup" => VK_VOLUME_UP,
        "volumedown" => VK_VOLUME_DOWN,
        "mute" => VK_VOLUME_MUTE,
        "playpause" => VK_MEDIA_PLAY_PAUSE,
        "nexttrack" => VK_MEDIA_NEXT_TRACK,
        "prevtrack" => VK_MEDIA_PREV_TRACK,
        "printscreen" => VK_SNAPSHOT,
        _ => {
            if let Some(n) = k.strip_prefix('f').and_then(|n| n.parse::<u16>().ok()).filter(|n| (1..=24).contains(n)) {
                return Ok(VIRTUAL_KEY(VK_F1.0 + n - 1));
            }
            let mut ch = k.chars();
            match (ch.next(), ch.next()) {
                (Some(c), None) if c.is_ascii_alphanumeric() => VIRTUAL_KEY(c.to_ascii_uppercase() as u16),
                (Some(c), None) => {
                    let vk = unsafe { VkKeyScanW(c as u16) };
                    if vk == -1 {
                        return Err(format!("unknown key \"{k}\""));
                    }
                    VIRTUAL_KEY((vk & 0xff) as u16)
                }
                _ => return Err(format!("unknown key \"{k}\"")),
            }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn combos() {
        assert_eq!(parse_combo("Ctrl+Shift+T").unwrap(), vec![VK_CONTROL, VK_SHIFT, VIRTUAL_KEY(b'T' as u16)]);
        assert_eq!(parse_combo("ctrl++").unwrap(), vec![VK_CONTROL, VK_OEM_PLUS]);
        assert_eq!(parse_combo("f5").unwrap(), vec![VK_F5]);
        assert_eq!(parse_combo("f").unwrap(), vec![VIRTUAL_KEY(b'F' as u16)]);
        assert!(parse_combo("banana").is_err());
        assert!(parse_combo("").is_err());
    }
}
