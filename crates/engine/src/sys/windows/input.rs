//! SendInput.

use windows::Win32::UI::Input::KeyboardAndMouse::*;

use crate::win::{keyboard_layout, virtual_screen, Rect};

pub type Key = VIRTUAL_KEY;
pub const SHIFT: Key = VK_SHIFT;
pub const PLUS: Key = VK_OEM_PLUS;

fn send(inputs: &[INPUT]) -> Result<(), String> {
    let n = unsafe { SendInput(inputs, std::mem::size_of::<INPUT>() as i32) };
    if n as usize == inputs.len() {
        Ok(())
    } else {
        Err("Windows blocked the input (secure or elevated window)".into())
    }
}

/// Windows maps 0-65536 back to a pixel by rounding down, so aim for the pixel's centre.
/// Aiming for its edge lands one pixel short on wide desktops.
fn normalized(x: i32, y: i32, v: Rect) -> (i32, i32) {
    let n = |p: i32, len: i32| (((p as i64 * 2 + 1) * 65536) / (len.max(1) as i64 * 2)) as i32;
    (n(x - v.x, v.w), n(y - v.y, v.h))
}

fn mouse(x: i32, y: i32, flags: MOUSE_EVENT_FLAGS, data: i32) -> INPUT {
    let (nx, ny) = normalized(x, y, virtual_screen());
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
    // Browsers and games read the scan code; without one, the key arrives nameless.
    let scan = unsafe { MapVirtualKeyW(vk.0 as u32, MAPVK_VK_TO_VSC) } as u16;
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: vk, wScan: scan, dwFlags: f, time: 0, dwExtraInfo: 0 } },
    }
}

/// How one character gets typed.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Stroke {
    /// A key that exists on the user's keyboard, with or without Shift.
    Key(VIRTUAL_KEY, bool),
    /// Anything else, sent as a character. Apps look these up late, so a burst of them
    /// can turn into copies of the last one. They have to be sent slowly, one at a time.
    Char(char),
}

fn stroke(c: char, layout: HKL, plain: bool) -> Stroke {
    match c {
        '\n' => return Stroke::Key(VK_RETURN, false),
        '\t' => return Stroke::Key(VK_TAB, false),
        _ if !plain || !(' '..='~').contains(&c) => return Stroke::Char(c),
        _ => {}
    }
    let r = unsafe { VkKeyScanExW(c as u16, layout) };
    let (vk, shift) = ((r & 0xff) as u16, (r >> 8) & 0xff);
    // Needs AltGr, isn't on this keyboard, or is an accent key that waits for the next letter.
    if r == -1 || shift > 1 || unsafe { MapVirtualKeyExW(vk as u32, MAPVK_VK_TO_CHAR, Some(layout)) } & 0x8000_0000 != 0 {
        return Stroke::Char(c);
    }
    Stroke::Key(VIRTUAL_KEY(vk), shift == 1)
}

/// Chinese, Japanese and Korean input methods would swallow plain letters.
fn composes(layout: HKL) -> bool {
    matches!(layout.0 as usize & 0x3ff, 0x04 | 0x11 | 0x12)
}

/// Pause after each `Stroke::Char`. 6 ms is known to lose text in Windows 11 Notepad.
#[allow(dead_code)]
const CHAR_PAUSE_MS: u64 = 12;

fn unicode(unit: u16, up: bool) -> INPUT {
    let f = if up { KEYEVENTF_UNICODE | KEYEVENTF_KEYUP } else { KEYEVENTF_UNICODE };
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: VIRTUAL_KEY(0), wScan: unit, dwFlags: f, time: 0, dwExtraInfo: 0 } },
    }
}

pub fn move_to(x: i32, y: i32, _dragging: bool) -> Result<(), String> {
    send(&[mouse(x, y, MOUSEEVENTF_MOVE, 0)])
}

pub fn button(x: i32, y: i32, right: bool, down: bool, _count: u8) -> Result<(), String> {
    let flag = match (right, down) {
        (false, true) => MOUSEEVENTF_LEFTDOWN,
        (false, false) => MOUSEEVENTF_LEFTUP,
        (true, true) => MOUSEEVENTF_RIGHTDOWN,
        (true, false) => MOUSEEVENTF_RIGHTUP,
    };
    send(&[mouse(x, y, flag, 0)])
}

/// One notch: positive is down or right.
pub fn wheel(way: i32, horizontal: bool) -> Result<(), String> {
    let (step, flag) = if horizontal { (120 * way, MOUSEEVENTF_HWHEEL) } else { (-120 * way, MOUSEEVENTF_WHEEL) };
    let mut i = mouse(0, 0, flag, step);
    i.Anonymous.mi.dwFlags = flag;
    send(&[i])
}

pub fn chord(keys: &[Key], down: bool) -> Result<(), String> {
    send(&keys.iter().map(|k| key(*k, !down)).collect::<Vec<_>>())
}

/// Text on its way into one window.
pub struct Typist(Vec<Stroke>);

impl Typist {
    pub fn new(text: &str, into: isize) -> Self {
        let layout = keyboard_layout(into);
        let plain = !composes(layout) && unsafe { GetKeyState(VK_CAPITAL.0 as i32) } & 1 == 0;
        Self(text.chars().map(|c| stroke(c, layout, plain)).collect())
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    /// Sends the next character from `i`. One key per tick at ~55 chars/sec avoids Win11 Notepad dropping keys.
    pub fn send(&mut self, i: usize) -> Result<(usize, u64), String> {
        let mut batch = Vec::with_capacity(8);
        if let Stroke::Char(c) = self.0[i] {
            let mut b = [0u16; 2];
            for u in c.encode_utf16(&mut b) {
                batch.extend([unicode(*u, false), unicode(*u, true)]);
            }
            send(&batch)?;
            return Ok((1, 18));
        }
        let Stroke::Key(vk, shift) = self.0[i] else {
            return Ok((1, 18));
        };
        if shift {
            batch.push(key(VK_SHIFT, false));
        }
        batch.extend([key(vk, false), key(vk, true)]);
        if shift {
            batch.push(key(VK_SHIFT, true));
        }
        send(&batch)?;
        Ok((1, if vk == VK_RETURN { 35 } else { 16 }))
    }
}

/// Reads current Unicode clipboard text (if any), ignoring non-text formats.
fn get_clipboard_text() -> Option<String> {
    use windows::Win32::Foundation::HGLOBAL;
    use windows::Win32::System::DataExchange::{CloseClipboard, GetClipboardData, OpenClipboard};
    use windows::Win32::System::Memory::{GlobalLock, GlobalUnlock};
    const CF_UNICODETEXT: u32 = 13;
    unsafe {
        if OpenClipboard(None).is_err() {
            return None;
        }
        let result = (|| {
            let handle = GetClipboardData(CF_UNICODETEXT).ok()?;
            let hg = HGLOBAL(handle.0);
            let ptr = GlobalLock(hg) as *const u16;
            if ptr.is_null() {
                return None;
            }
            let mut len = 0usize;
            while *ptr.add(len) != 0 {
                len += 1;
            }
            let s = String::from_utf16_lossy(std::slice::from_raw_parts(ptr, len));
            let _ = GlobalUnlock(hg);
            Some(s)
        })();
        let _ = CloseClipboard();
        result
    }
}

/// Writes UTF-16 text into the Windows clipboard.
fn set_clipboard_text(text: &str) -> bool {
    use windows::Win32::Foundation::HANDLE;
    use windows::Win32::System::DataExchange::{CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData};
    use windows::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE};
    const CF_UNICODETEXT: u32 = 13;
    let wide: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
    let bytes = wide.len() * std::mem::size_of::<u16>();
    unsafe {
        if OpenClipboard(None).is_err() {
            return false;
        }
        let ok = (|| {
            let _ = EmptyClipboard();
            let Ok(mem) = GlobalAlloc(GMEM_MOVEABLE, bytes) else { return false };
            let ptr = GlobalLock(mem) as *mut u16;
            if ptr.is_null() {
                return false;
            }
            std::ptr::copy_nonoverlapping(wide.as_ptr(), ptr, wide.len());
            let _ = GlobalUnlock(mem);
            SetClipboardData(CF_UNICODETEXT, Some(HANDLE(mem.0))).is_ok()
        })();
        let _ = CloseClipboard();
        ok
    }
}

/// Pastes multi-character text reliably via clipboard + Ctrl+V (preserves prior clipboard text).
/// Avoids Windows 11 Notepad and Electron apps dropping/scrambling rapid SendInput keystrokes.
pub fn paste_text(text: &str) -> bool {
    let previous = get_clipboard_text();
    let normalized = text.replace("\r\n", "\n").replace('\n', "\r\n");
    if !set_clipboard_text(&normalized) {
        return false;
    }
    std::thread::sleep(std::time::Duration::from_millis(20));
    let keys = [VK_CONTROL, VIRTUAL_KEY('V' as u16)];
    let ok = chord(&keys, true).is_ok();
    std::thread::sleep(std::time::Duration::from_millis(20));
    let _ = chord(&[VIRTUAL_KEY('V' as u16), VK_CONTROL], false);
    // Give the target app time to read the clipboard before restoring the user's previous text.
    std::thread::sleep(std::time::Duration::from_millis(140));
    if let Some(old) = previous {
        let _ = set_clipboard_text(&old);
    }
    ok
}

/// The key, and whether it needs Shift, as "?" does.
pub fn parse_key(k: &str) -> Result<(Key, bool), String> {
    let mut ch = k.chars();
    let shift = match (ch.next(), ch.next()) {
        (Some(c), None) if !c.is_alphanumeric() => {
            let r = unsafe { VkKeyScanW(c as u16) };
            r != -1 && r >> 8 == 1
        }
        _ => false,
    };
    Ok((named(k)?, shift))
}

fn named(k: &str) -> Result<Key, String> {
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
    fn clicks_land_on_the_exact_pixel() {
        for v in [Rect { x: 0, y: 0, w: 1920, h: 1080 }, Rect { x: -2560, y: -300, w: 6400, h: 2160 }, Rect { x: 0, y: 0, w: 1366, h: 768 }] {
            for (x, y) in (0..v.w).map(|i| (v.x + i, v.y + i % v.h)) {
                let (nx, ny) = normalized(x, y, v);
                let back = (v.x + ((nx as i64 * v.w as i64) >> 16) as i32, v.y + ((ny as i64 * v.h as i64) >> 16) as i32);
                assert_eq!(back, (x, y));
            }
        }
    }

    #[test]
    fn odd_characters_are_never_sent_as_keys() {
        let layout = unsafe { GetKeyboardLayout(0) };
        for c in ['é', '“', 'न', '你', '😀'] {
            assert_eq!(stroke(c, layout, true), Stroke::Char(c));
        }
        assert_eq!(stroke('a', layout, false), Stroke::Char('a'));
        assert_eq!(stroke('\n', layout, false), Stroke::Key(VK_RETURN, false));
    }
}
