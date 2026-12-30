//! Windows and displays, from the window server. Everything is in points, which is also
//! what mouse events and accessibility use.

use std::time::{Duration, Instant};

use super::ffi::*;
use crate::win::{hop, Rect, Win, POINTER_TITLE};

pub(super) fn rect(r: CGRect) -> Rect {
    Rect { x: r.origin.x.round() as i32, y: r.origin.y.round() as i32, w: r.size.w.round() as i32, h: r.size.h.round() as i32 }
}

struct Raw {
    id: isize,
    pid: i32,
    layer: i32,
    owner: String,
    title: String,
    rect: Rect,
}

/// Windows on screen, front first.
fn all() -> Vec<Raw> {
    // On-screen windows, without the desktop's own.
    let Some(list) = Cf(unsafe { CGWindowListCopyWindowInfo(1 | 1 << 4, 0) }).some() else { return Vec::new() };
    list.list()
        .into_iter()
        .filter_map(|w| {
            let n = |k: &str| w.get(k).number();
            let b = w.get("kCGWindowBounds").some()?;
            let side = |k: &str| b.get(k).number().unwrap_or(0.0).round() as i32;
            let r = Rect { x: side("X"), y: side("Y"), w: side("Width"), h: side("Height") };
            (n("kCGWindowAlpha").unwrap_or(1.0) > 0.0 && r.w > 1 && r.h > 1).then(|| Raw {
                id: n("kCGWindowNumber").unwrap_or(0.0) as isize,
                pid: n("kCGWindowOwnerPID").unwrap_or(0.0) as i32,
                layer: n("kCGWindowLayer").unwrap_or(0.0) as i32,
                owner: w.get("kCGWindowOwnerName").text().unwrap_or_default(),
                title: w.get("kCGWindowName").text().unwrap_or_default(),
                rect: r,
            })
        })
        .collect()
}

/// Ordinary app windows. Menus, the Dock and floating panels sit on other layers.
fn normal() -> impl Iterator<Item = Raw> {
    all().into_iter().filter(|w| w.layer == 0 && w.rect.w > 40 && w.rect.h > 40)
}

fn me() -> i32 {
    std::process::id() as i32
}

/// "/Applications/Safari.app" for a program inside it.
fn bundle(pid: i32) -> String {
    let mut buf = [0u8; 4096];
    let n = unsafe { proc_pidpath(pid, buf.as_mut_ptr() as _, buf.len() as u32) };
    let p = String::from_utf8_lossy(&buf[..n.max(0) as usize]).to_string();
    p.find(".app/").map(|i| p[..i + 4].to_string()).unwrap_or(p)
}

fn win(r: Raw) -> Win {
    Win {
        hwnd: r.id,
        title: if r.title.is_empty() { r.owner.clone() } else { r.title },
        process: r.owner.to_lowercase(),
        path: bundle(r.pid),
        class: String::new(),
        pid: r.pid as u32,
        rect: r.rect,
        elevated: false,
    }
}

pub fn dpi_aware() {}

pub fn info(hwnd: isize) -> Option<Win> {
    all().into_iter().find(|w| w.id == hwnd).map(win)
}

/// The app that gets the keyboard. Its windows aren't always the topmost ones.
fn active() -> Option<i32> {
    let system = Cf(unsafe { AXUIElementCreateSystemWide() });
    unsafe { AXUIElementSetMessagingTimeout(system.0, 0.2) };
    let app = system.attr("AXFocusedApplication")?;
    let mut pid = 0;
    (unsafe { AXUIElementGetPid(app.0, &mut pid) } == 0).then_some(pid)
}

fn front() -> Option<Raw> {
    match active() {
        // Our own bar floats above the ordinary windows, so any layer counts.
        Some(pid) if pid == me() => all().into_iter().find(|w| w.pid == pid),
        Some(pid) => normal().find(|w| w.pid == pid),
        None => normal().next(),
    }
}

pub fn foreground() -> Option<Win> {
    front().map(win)
}

pub fn foreground_hwnd() -> isize {
    front().map_or(0, |w| w.id)
}

/// App windows, front first, excluding our own.
pub fn list() -> Vec<Win> {
    normal().filter(|w| w.pid != me()).map(win).collect()
}

/// The list only has windows that are on screen.
pub fn minimized(_hwnd: isize) -> bool {
    false
}

/// Menus are found through the app's accessibility tree instead.
pub fn popups_of(_win: &Win) -> Vec<isize> {
    Vec::new()
}

pub fn own_rects() -> Vec<Rect> {
    all().into_iter().filter(|w| w.pid == me() && w.title != POINTER_TITLE).map(|w| w.rect).collect()
}

/// Whether windows can be see-through.
pub fn composited() -> bool {
    true
}

pub fn is_own_at(x: i32, y: i32) -> bool {
    own_rects().iter().any(|r| r.contains(x, y))
}

pub fn is_own(hwnd: isize) -> bool {
    all().iter().any(|w| w.id == hwnd && w.pid == me())
}

pub fn dodge(x: i32, y: i32) -> bool {
    hop(x, y)
}

pub fn display_of(hwnd: isize) -> Rect {
    let mut id = unsafe { CGMainDisplayID() };
    if let Some(w) = all().into_iter().find(|w| w.id == hwnd) {
        let (x, y) = w.rect.center();
        let mut n = 0;
        let mut found = 0;
        let r = unsafe { CGGetDisplaysWithPoint(CGPoint { x: x as f64, y: y as f64 }, 1, &mut found, &mut n) };
        if r == 0 && n > 0 {
            id = found;
        }
    }
    rect(unsafe { CGDisplayBounds(id) })
}

pub fn activate(hwnd: isize) -> bool {
    let Some(w) = all().into_iter().find(|w| w.id == hwnd) else { return false };
    let app = Cf(unsafe { AXUIElementCreateApplication(w.pid) });
    unsafe { AXUIElementSetMessagingTimeout(app.0, 0.5) };
    // The window with the same place on screen, so the right one of several comes up.
    if let Some(list) = app.attr("AXWindows") {
        let at = |e: &Cf| {
            let p = e.attr("AXPosition")?.point()?;
            Some((p.x.round() as i32 - w.rect.x).abs() + (p.y.round() as i32 - w.rect.y).abs())
        };
        if let Some(e) = list.list().iter().find(|e| at(e).is_some_and(|d| d < 4)) {
            unsafe { AXUIElementPerformAction(e.0, Cf::str("AXRaise").0) };
        }
    }
    app.set("AXFrontmost");
    let t0 = Instant::now();
    while t0.elapsed() < Duration::from_millis(700) {
        if foreground_hwnd() == hwnd {
            return true;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    false
}
