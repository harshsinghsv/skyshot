//! Windows, displays and process facts, from Win32.

use windows::core::{BOOL, PWSTR};
use windows::Win32::Foundation::{CloseHandle, HANDLE, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{DwmFlush, DwmGetWindowAttribute, DWMWA_CLOAKED};
use windows::Win32::Graphics::Gdi::{
    CreateRectRgn, GetMonitorInfoW, GetWindowRgnBox, MonitorFromWindow, SetWindowRgn, MONITORINFO, MONITOR_DEFAULTTOPRIMARY,
};
use windows::Win32::Security::{
    GetSidSubAuthority, GetSidSubAuthorityCount, GetTokenInformation, TokenIntegrityLevel,
    TOKEN_MANDATORY_LABEL, TOKEN_QUERY,
};
use windows::Win32::System::Threading::{
    AttachThreadInput, GetCurrentProcess, GetCurrentThreadId, OpenProcess, OpenProcessToken,
    QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::HiDpi::{
    SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetKeyboardLayout, HKL};
use windows::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};
use windows::Win32::UI::WindowsAndMessaging::*;

use crate::win::{Rect, Win};

fn from_win(r: RECT) -> Rect {
    Rect { x: r.left, y: r.top, w: r.right - r.left, h: r.bottom - r.top }
}

fn h(hwnd: isize) -> HWND {
    HWND(hwnd as *mut _)
}

pub fn dpi_aware() {
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
}

fn pid_of(hwnd: HWND) -> u32 {
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };
    pid
}

fn title_of(hwnd: HWND) -> String {
    let mut buf = [0u16; 512];
    let n = unsafe { GetWindowTextW(hwnd, &mut buf) };
    String::from_utf16_lossy(&buf[..n.max(0) as usize])
}

fn class_of(hwnd: HWND) -> String {
    let mut buf = [0u16; 128];
    let n = unsafe { GetClassNameW(hwnd, &mut buf) };
    String::from_utf16_lossy(&buf[..n.max(0) as usize])
}

fn rect_of(hwnd: HWND) -> Rect {
    let mut r = RECT::default();
    unsafe {
        let _ = GetWindowRect(hwnd, &mut r);
    }
    from_win(r)
}

unsafe fn integrity(token: HANDLE) -> u32 {
    let mut need = 0;
    let _ = GetTokenInformation(token, TokenIntegrityLevel, None, 0, &mut need);
    // u64 storage keeps the TOKEN_MANDATORY_LABEL aligned.
    let mut buf = vec![0u64; (need as usize).div_ceil(8).max(1)];
    if GetTokenInformation(token, TokenIntegrityLevel, Some(buf.as_mut_ptr() as *mut _), need, &mut need).is_err() {
        return 0;
    }
    let label = &*(buf.as_ptr() as *const TOKEN_MANDATORY_LABEL);
    let n = *GetSidSubAuthorityCount(label.Label.Sid);
    if n == 0 { 0 } else { *GetSidSubAuthority(label.Label.Sid, n as u32 - 1) }
}

fn own_integrity() -> u32 {
    static LEVEL: std::sync::OnceLock<u32> = std::sync::OnceLock::new();
    *LEVEL.get_or_init(|| unsafe {
        let mut token = HANDLE::default();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token).is_err() {
            return 0x2000;
        }
        let l = integrity(token);
        let _ = CloseHandle(token);
        l
    })
}

/// (full image path, elevated above us)
fn process_facts(pid: u32) -> (String, bool) {
    unsafe {
        let Ok(p) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else {
            return (String::new(), true);
        };
        let mut buf = vec![0u16; 1024];
        let mut n = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(p, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut n).is_ok();
        let path = if ok { String::from_utf16_lossy(&buf[..n as usize]) } else { String::new() };
        let mut token = HANDLE::default();
        let elevated = if OpenProcessToken(p, TOKEN_QUERY, &mut token).is_ok() {
            let l = integrity(token);
            let _ = CloseHandle(token);
            l > own_integrity() && l >= 0x3000
        } else {
            own_integrity() < 0x3000
        };
        let _ = CloseHandle(p);
        (path, elevated)
    }
}

pub fn info(hwnd: isize) -> Option<Win> {
    if hwnd == 0 {
        return None;
    }
    let pid = pid_of(h(hwnd));
    if pid == 0 {
        return None;
    }
    let (path, elevated) = process_facts(pid);
    let process = path.rsplit('\\').next().unwrap_or("").to_lowercase();
    let process = process.strip_suffix(".exe").unwrap_or(&process).to_string();
    Some(Win { hwnd, title: title_of(h(hwnd)), process, path, class: class_of(h(hwnd)), pid, rect: rect_of(h(hwnd)), elevated })
}

pub fn foreground() -> Option<Win> {
    info(unsafe { GetForegroundWindow() }.0 as isize)
}

/// The keyboard layout the window's own thread is using.
pub fn keyboard_layout(hwnd: isize) -> HKL {
    unsafe { GetKeyboardLayout(GetWindowThreadProcessId(h(hwnd), None)) }
}

pub fn foreground_hwnd() -> isize {
    unsafe { GetForegroundWindow() }.0 as isize
}

fn enumerate() -> Vec<HWND> {
    unsafe extern "system" fn cb(hwnd: HWND, l: LPARAM) -> BOOL {
        (*(l.0 as *mut Vec<HWND>)).push(hwnd);
        BOOL(1)
    }
    let mut v: Vec<HWND> = Vec::new();
    unsafe {
        let _ = EnumWindows(Some(cb), LPARAM(&mut v as *mut _ as isize));
    }
    v
}

fn shown(hwnd: HWND) -> bool {
    unsafe {
        if !IsWindowVisible(hwnd).as_bool() {
            return false;
        }
        let mut cloaked = 0u32;
        let _ = DwmGetWindowAttribute(hwnd, DWMWA_CLOAKED, &mut cloaked as *mut _ as *mut _, 4);
        cloaked == 0
    }
}

/// Titled app windows in z-order, top first, excluding our own.
pub fn list() -> Vec<Win> {
    let me = std::process::id();
    enumerate()
        .into_iter()
        .filter(|&w| {
            let ex = unsafe { GetWindowLongW(w, GWL_EXSTYLE) } as u32;
            shown(w) && ex & WS_EX_TOOLWINDOW.0 == 0 && pid_of(w) != me
        })
        .filter_map(|w| info(w.0 as isize))
        .filter(|w| !w.title.is_empty() && w.title != "Program Manager" && w.process != "textinputhost")
        .collect()
}

pub fn minimized(hwnd: isize) -> bool {
    unsafe { IsIconic(h(hwnd)).as_bool() }
}

/// Menus and drop-downs are separate top-level windows of the same process.
pub fn popups_of(win: &Win) -> Vec<isize> {
    let mut out = Vec::new();
    for w in enumerate() {
        if w.0 as isize == win.hwnd {
            break;
        }
        let r = rect_of(w);
        if shown(w) && pid_of(w) == win.pid && r.w > 20 && r.h > 20 {
            out.push(w.0 as isize);
        }
        if out.len() == 3 {
            break;
        }
    }
    out
}

/// Stops Windows drawing its old title bar, which it brings back for any window with a region.
/// Call it on the window's own thread.
pub fn bare(hwnd: isize) {
    unsafe extern "system" fn proc(w: HWND, msg: u32, wp: WPARAM, lp: LPARAM, _: usize, _: usize) -> LRESULT {
        const DRAW_CAPTION: u32 = 0xAE;
        const DRAW_FRAME: u32 = 0xAF;
        match msg {
            WM_NCPAINT | DRAW_CAPTION | DRAW_FRAME => LRESULT(0),
            // -1 means "don't repaint the frame".
            WM_NCACTIVATE => DefSubclassProc(w, msg, wp, LPARAM(-1)),
            _ => DefSubclassProc(w, msg, wp, lp),
        }
    }
    unsafe {
        let _ = SetWindowSubclass(h(hwnd), Some(proc), 1, 0);
    }
}

/// Cuts our window down to `r`, so clicks beside what it shows reach the app underneath.
pub fn clip(hwnd: isize, r: Rect) {
    unsafe {
        SetWindowRgn(h(hwnd), Some(CreateRectRgn(r.x, r.y, r.x + r.w, r.y + r.h)), true);
    }
}

/// The part of a window that `clip` left.
fn seen_of(hwnd: HWND) -> Rect {
    let (r, mut c) = (rect_of(hwnd), RECT::default());
    let cut = unsafe { GetWindowRgnBox(hwnd, &mut c) }.0 > 1;
    if cut { Rect { x: r.x + c.left, y: r.y + c.top, w: c.right - c.left, h: c.bottom - c.top } } else { r }
}

/// Our windows on screen, without the cursor, which is the only one that lets clicks through.
fn ours() -> impl Iterator<Item = HWND> {
    let me = std::process::id();
    enumerate().into_iter().filter(move |&w| pid_of(w) == me && shown(w) && unsafe { GetWindowLongW(w, GWL_EXSTYLE) } as u32 & WS_EX_TRANSPARENT.0 == 0)
}

/// Puts the cursor's window there, above everything else, without taking the keyboard.
pub fn put(hwnd: isize, x: i32, y: i32) {
    unsafe {
        let _ = SetWindowPos(h(hwnd), Some(HWND_TOPMOST), x, y, 0, 0, SWP_NOSIZE | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS);
    }
}

/// Makes a hidden window nothing but what it shows: no frame, no place in the taskbar or
/// Alt+Tab, and every click goes through it. Call it on the window's own thread.
pub fn ghost(hwnd: isize) {
    let ex = WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_TOPMOST;
    unsafe {
        SetWindowLongW(h(hwnd), GWL_STYLE, (WS_POPUP | WS_CLIPCHILDREN).0 as i32);
        SetWindowLongW(h(hwnd), GWL_EXSTYLE, ex.0 as i32);
        let _ = SetWindowPos(h(hwnd), None, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED);
    }
    bare(hwnd);
}

/// Shows or hides a window of ours without ever giving it the keyboard.
pub fn appear(hwnd: isize, on: bool) {
    unsafe {
        let _ = ShowWindowAsync(h(hwnd), if on { SW_SHOWNOACTIVATE } else { SW_HIDE });
    }
}

/// Leaves a window of ours out of pictures of the screen. On the screen itself nothing changes.
pub fn unseen(hwnd: isize, on: bool) {
    unsafe {
        let _ = SetWindowDisplayAffinity(h(hwnd), if on { WDA_EXCLUDEFROMCAPTURE } else { WDA_NONE });
        if on {
            // It counts from the next time the desktop is drawn.
            let _ = DwmFlush();
            let _ = DwmFlush();
        }
    }
}

/// Whether windows can be see-through.
pub fn composited() -> bool {
    true
}

pub fn own_rects() -> Vec<Rect> {
    ours().map(seen_of).filter(|r| r.w > 1 && r.h > 1).collect()
}

pub fn is_own_at(x: i32, y: i32) -> bool {
    pid_of(unsafe { WindowFromPoint(POINT { x, y }) }) == std::process::id()
}

pub fn is_own(hwnd: isize) -> bool {
    pid_of(h(hwnd)) == std::process::id()
}

/// If our own HUD covers a click target, hop it to the other end of the screen.
pub fn dodge(x: i32, y: i32) -> bool {
    let mut moved = false;
    for w in ours() {
        let r = rect_of(w);
        if !seen_of(w).contains(x, y) {
            continue;
        }
        let d = display_of(w.0 as isize);
        let ny = if y > d.y + d.h / 2 { d.y + 24 } else { d.y + d.h - r.h - 72 };
        unsafe {
            let _ = SetWindowPos(w, None, r.x, ny, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
        }
        moved = true;
    }
    moved
}

pub fn display_of(hwnd: isize) -> Rect {
    unsafe {
        let m = MonitorFromWindow(h(hwnd), MONITOR_DEFAULTTOPRIMARY);
        let mut i = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
        let _ = GetMonitorInfoW(m, &mut i);
        from_win(i.rcMonitor)
    }
}

pub fn virtual_screen() -> Rect {
    unsafe {
        Rect {
            x: GetSystemMetrics(SM_XVIRTUALSCREEN),
            y: GetSystemMetrics(SM_YVIRTUALSCREEN),
            w: GetSystemMetrics(SM_CXVIRTUALSCREEN).max(1),
            h: GetSystemMetrics(SM_CYVIRTUALSCREEN).max(1),
        }
    }
}

pub fn activate(hwnd: isize) -> bool {
    unsafe {
        let w = h(hwnd);
        if IsIconic(w).as_bool() {
            let _ = ShowWindow(w, SW_RESTORE);
        }
        if GetForegroundWindow() == w || SetForegroundWindow(w).as_bool() && GetForegroundWindow() == w {
            return true;
        }
        // Windows only lets the foreground thread hand focus over, so borrow its input queue.
        let fg = GetWindowThreadProcessId(GetForegroundWindow(), None);
        let me = GetCurrentThreadId();
        let _ = AttachThreadInput(me, fg, true);
        let _ = BringWindowToTop(w);
        let _ = SetForegroundWindow(w);
        let _ = AttachThreadInput(me, fg, false);
        GetForegroundWindow() == w
    }
}
