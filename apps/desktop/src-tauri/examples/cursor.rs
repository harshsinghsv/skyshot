//! The end-to-end check with SkyShot's cursor and bar on screen. It uses your mouse for about a
//! minute, and leaves pictures of what it looked like. Needs `npm run build` first:
//!
//!     cargo run -p skyshot --features tauri/custom-protocol --example cursor

#[path = "../src/cursor.rs"]
mod cursor;
#[allow(dead_code)]
#[path = "../../../../crates/engine/examples/e2e.rs"]
mod e2e;

use std::process::Command;
use std::sync::atomic::{AtomicU32, Ordering::SeqCst};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use cursor::Cursor;
use serde_json::json;
use skyshot_engine::win::{self, Pointer, Rect};
use skyshot_engine::{capture, Event};
use tauri::{AppHandle, Emitter, LogicalSize, Manager, PhysicalPosition, WebviewWindow};

const WIDTH: f64 = 380.0;

struct Shown {
    size: (f64, f64),
}

fn window(app: &AppHandle) -> Option<WebviewWindow> {
    app.get_webview_window("main")
}

fn rest(ms: u64) {
    std::thread::sleep(Duration::from_millis(ms));
}

/// The whole screen, as the user sees it.
fn picture(name: &str) {
    let file = format!("cursor-{name}.png");
    let _ = if cfg!(target_os = "macos") {
        Command::new("screencapture").args(["-x", &file]).status()
    } else if cfg!(target_os = "linux") {
        Command::new("import").args(["-window", "root", &file]).status()
    } else {
        return;
    };
}

/// Where the tip of the cursor really is, in what the engine counts in.
fn tip(app: &AppHandle) -> Option<(f64, f64)> {
    let w = app.get_webview_window("cursor")?;
    let (p, s) = (w.outer_position().ok()?, w.scale_factor().ok()?);
    let all = if cfg!(target_os = "macos") { (p.x as f64 / s + 22.0, p.y as f64 / s + 20.0) } else { (p.x as f64 + 22.0 * s, p.y as f64 + 20.0 * s) };
    Some(all)
}

/// On Linux the window stays up, and the pictures show whether anything is in it.
fn visible(app: &AppHandle, c: &Cursor) -> bool {
    if cfg!(target_os = "linux") {
        return !c.covers().is_empty();
    }
    app.get_webview_window("cursor").is_some_and(|w| w.is_visible().unwrap_or(false))
}

/// Waits for what the window system does in its own time.
fn soon(f: impl Fn() -> bool) -> bool {
    let t = Instant::now();
    while !f() {
        if t.elapsed() > Duration::from_secs(2) {
            return false;
        }
        rest(10);
    }
    true
}

/// The cursor on its own, before any task. Gives back how many checks failed.
fn alone(app: &AppHandle, c: &Cursor, target: isize) -> u32 {
    let mut failures = 0;
    let mut check = |what: &str, ok: bool, detail: String| {
        println!("  {} {what} {detail}", if ok { "PASS" } else { "FAIL" });
        failures += !ok as u32;
    };
    println!("\nthe cursor");
    c.ready();
    check("has a window", soon(|| app.get_webview_window("cursor").is_some()), String::new());
    rest(3000);
    win::activate(target);
    rest(700);
    let front = win::foreground_hwnd();
    check("the test window is in front", front == target, format!("({front}, not {target})"));
    check("stays in the logo at first", !visible(app, c) && c.covers().is_empty(), String::new());
    let r = win::info(target).map(|w| w.rect).unwrap_or_default();
    let screen = win::display_of(target);
    let own = win::own_rects();
    picture("1-home");

    let last = (r.x + r.w - 90, r.y + r.h - 40);
    let around = Rect { x: last.0 - 60, y: last.1 - 50, w: 140, h: 85 };
    let before = capture::thumb(around);
    for to in [(r.x + 80, r.y + 90), (screen.x + screen.w - 60, screen.y + screen.h - 60), (screen.x + 60, screen.y + screen.h / 2), last] {
        let t = Instant::now();
        c.fly(to.0, to.1, &|| true);
        let took = t.elapsed();
        let near = || tip(app).is_some_and(|p| (p.0 - to.0 as f64).abs() < 2.0 && (p.1 - to.1 as f64).abs() < 2.0);
        let there = soon(near);
        check("lands where it should", there && visible(app, c) && took < Duration::from_millis(600), format!("({to:?}, is at {:?}, {took:?})", tip(app)));
    }
    rest(400);
    let after = capture::thumb(around);
    let differs = before.zip(after).map(|(b, a)| a.cells(&b));
    check("isn't taken for a change on screen", differs.as_ref().is_some_and(|c| c.is_empty()), format!("({differs:?})"));
    check("isn't one of SkyShot's windows in the way", win::own_rects().len() == own.len(), format!("({:?})", win::own_rects()));
    check("leaves the keyboard where it was", win::foreground_hwnd() == front, format!("({})", win::foreground_hwnd()));
    picture("2-out");
    c.tap();
    rest(60);
    picture("3-tap");

    let n = std::cell::Cell::new(0);
    c.fly(screen.x + 60, screen.y + 60, &|| {
        n.set(n.get() + 1);
        n.get() < 5
    });
    let stop = c.covers();
    check("stops halfway when told", n.get() == 5, format!("({stop:?})"));
    c.home();
    check("goes home", soon(|| !visible(app, c) && c.covers().is_empty()), String::new());
    check("and still leaves the keyboard alone", win::foreground_hwnd() == front, format!("({})", win::foreground_hwnd()));
    rest(300);
    picture("4-home-again");
    failures
}

/// What the app does with what the engine tells it.
fn heard(app: &AppHandle, c: &Cursor, e: &Event) {
    static CLICKS: AtomicU32 = AtomicU32::new(0);
    let _ = app.emit("engine", e);
    match e {
        Event::Started { .. } => c.ready(),
        Event::State { state: "yielded" | "paused" } | Event::Finished { .. } => c.home(),
        Event::Action { label, .. } if label.contains("Greet") && CLICKS.fetch_add(1, SeqCst) == 0 => {
            std::thread::spawn(|| picture("5-working"));
        }
        _ => {}
    }
}

fn main() {
    win::dpi_aware();
    let config = json!({"provider": "nvidia", "models": {"nvidia": "scripted"}, "bases": {}, "effort": "instant", "vision": true, "ask_first": true, "voice_replies": false, "name_only": false, "stt_provider": "", "stt_model": "", "theme": "light"});
    let snapshot = json!({"config": config, "presets": [{"id": "nvidia", "name": "NVIDIA", "base": "", "key_url": "", "local": false, "sign_in": false, "stt": ""}], "tested": {}, "connected": {"nvidia": true}, "hotkey": "", "key_store": "", "version": "", "running": false, "voice": false, "voice_by": "", "account": "", "speech_here": false, "speech_size": 0, "unfinished": null});
    #[cfg_attr(not(target_os = "linux"), allow(unused_mut))]
    let mut context = tauri::generate_context!();
    #[cfg(target_os = "linux")]
    context.config_mut().app.windows.iter_mut().for_each(|w| w.resizable = true);
    tauri::Builder::default()
        .manage(Mutex::new(Shown { size: (160.0, 112.0) }))
        .invoke_handler(move |i| {
            match i.message.command() {
                "snapshot" => i.resolver.resolve(snapshot.clone()),
                "fit" => {
                    if let tauri::ipc::InvokeBody::Json(v) = i.message.payload() {
                        let size = (v["width"].as_f64().unwrap_or(160.0), v["height"].as_f64().unwrap_or(112.0));
                        let app = i.message.webview_ref().app_handle();
                        app.state::<Mutex<Shown>>().lock().unwrap().size = size;
                        if let Some(w) = window(app) {
                            let _ = w.set_size(LogicalSize::new(WIDTH, size.1));
                        }
                    }
                    i.resolver.resolve(false)
                }
                _ => i.resolver.resolve(()),
            }
            true
        })
        .setup(|app| {
            let app = app.handle().clone();
            let bar = window(&app).expect("bar");
            let _ = bar.set_focusable(false);
            #[cfg(not(windows))]
            let _ = bar.set_visible_on_all_workspaces(true);
            if let Ok(Some(m)) = bar.current_monitor() {
                let x = m.position().x + (m.size().width as i32 - (WIDTH * m.scale_factor()) as i32) / 2;
                let _ = bar.set_position(PhysicalPosition::new(x, m.work_area().position.y + 4));
            }
            let _ = bar.show();
            let c = Cursor::new(app.clone());
            win::set_pointer(c.clone());
            std::thread::spawn(move || {
                let (a, b) = ((app.clone(), c.clone()), (app, c));
                tokio::runtime::Runtime::new().unwrap().block_on(e2e::run(move |e| heard(&a.0, &a.1, e), move |target| alone(&b.0, &b.1, target)));
            });
            Ok(())
        })
        .run(context)
        .unwrap();
}
