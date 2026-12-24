//! Notices the user's *physical* mouse and keyboard while the agent is working.

use std::cell::RefCell;
use std::sync::{Arc, OnceLock};

use windows::Win32::Foundation::{LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_CONTROL, VK_ESCAPE, VK_SHIFT};
use windows::Win32::UI::WindowsAndMessaging::*;

use crate::gate::{now_ms, Gate};
use crate::win;

/// Pixels of real mouse travel within the window below that count as "I've got it".
const TRAVEL: i32 = 60;
const TRAVEL_WINDOW_MS: u64 = 300;

struct State {
    gate: Arc<Gate>,
    on_stop: Box<dyn Fn() + Send + Sync>,
}

static STATE: OnceLock<State> = OnceLock::new();

#[derive(Default)]
struct Track {
    last: Option<POINT>,
    travel: i32,
    since: u64,
    esc: u64,
}

thread_local!(static TRACK: RefCell<Track> = RefCell::new(Track::default()));

/// `on_stop` fires on a physical double-tap of Esc.
pub fn install(gate: Arc<Gate>, on_stop: impl Fn() + Send + Sync + 'static) {
    if STATE.set(State { gate, on_stop: Box::new(on_stop) }).is_err() {
        return;
    }
    std::thread::Builder::new()
        .name("skyshot-hooks".into())
        .spawn(|| unsafe {
            let _m = SetWindowsHookExW(WH_MOUSE_LL, Some(on_mouse), None, 0);
            let _k = SetWindowsHookExW(WH_KEYBOARD_LL, Some(on_key), None, 0);
            let mut msg = MSG::default();
            while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
                DispatchMessageW(&msg);
            }
        })
        .expect("spawn hook thread");
}

unsafe extern "system" fn on_mouse(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    if code >= 0 {
        if let Some(s) = STATE.get().filter(|s| s.gate.armed()) {
            let m = &*(l.0 as *const MSLLHOOKSTRUCT);
            let ours = m.flags & LLMHF_INJECTED != 0;
            TRACK.with_borrow_mut(|t| {
                let step = t.last.map_or(0, |p| (m.pt.x - p.x).abs() + (m.pt.y - p.y).abs());
                t.last = Some(m.pt);
                if ours || win::is_own_at(m.pt.x, m.pt.y) {
                    return;
                }
                if w.0 as u32 == WM_MOUSEMOVE {
                    let now = now_ms();
                    if now - t.since > TRAVEL_WINDOW_MS {
                        t.since = now;
                        t.travel = 0;
                    }
                    t.travel += step;
                    if t.travel > TRAVEL {
                        s.gate.user_input();
                    }
                } else {
                    s.gate.user_input();
                }
            });
        }
    }
    CallNextHookEx(None, code, w, l)
}

unsafe extern "system" fn on_key(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    if code >= 0 && matches!(w.0 as u32, WM_KEYDOWN | WM_SYSKEYDOWN) {
        if let Some(s) = STATE.get().filter(|s| s.gate.armed()) {
            let k = &*(l.0 as *const KBDLLHOOKSTRUCT);
            if !k.flags.contains(LLKHF_INJECTED) {
                let modifier = matches!(k.vkCode, 0x10..=0x12 | 0x5B | 0x5C | 0xA0..=0xA5);
                let hotkey = GetAsyncKeyState(VK_CONTROL.0 as i32) < 0 && GetAsyncKeyState(VK_SHIFT.0 as i32) < 0;
                if k.vkCode == VK_ESCAPE.0 as u32 {
                    let now = now_ms();
                    let double = TRACK.with_borrow_mut(|t| {
                        let d = t.esc != 0 && now - t.esc < 600;
                        t.esc = if d { 0 } else { now };
                        d
                    });
                    if double {
                        (s.on_stop)();
                    }
                } else if !modifier && !hotkey && !win::is_own(win::foreground_hwnd()) {
                    s.gate.user_input();
                }
            }
        }
    }
    CallNextHookEx(None, code, w, l)
}
