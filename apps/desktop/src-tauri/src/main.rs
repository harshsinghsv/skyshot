#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};

use serde::Serialize;
use skyshot_engine::provider::{self, Preset, PRESETS};
use skyshot_engine::{config, sys, win, Config, Engine, Event};
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, LogicalSize, Manager, PhysicalPosition, State, WebviewWindow, WindowEvent};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};
use tauri_plugin_opener::OpenerExt;

const HOTKEY: &str = "ctrl+shift+space";
const HOME: (f64, f64) = (590.0, 84.0);
const LISTEN: (f64, f64) = (208.0, 124.0);
const PANEL: (f64, f64) = (760.0, 600.0);
const PILL: (f64, f64) = (438.0, 198.0);
const ASK: (f64, f64) = (438.0, 282.0);

type Res<T> = Result<T, String>;

/// Whether the window is currently the small status bar.
struct Compact(AtomicBool);

#[derive(Serialize)]
struct Snapshot {
    config: Config,
    presets: &'static [Preset],
    connected: BTreeMap<&'static str, bool>,
    hotkey: &'static str,
    key_store: &'static str,
    running: bool,
    voice: bool,
    voice_ready: bool,
}

fn window(app: &AppHandle) -> Option<WebviewWindow> {
    app.get_webview_window("main")
}

/// Keep the prompt centered and the floating controls near the top of the desktop.
fn shape(app: &AppHandle, size: (f64, f64), compact: bool) {
    let Some(w) = window(app) else { return };
    let was = app.state::<Compact>().0.swap(compact, SeqCst);
    let _ = w.set_focusable(!compact);
    let _ = w.set_always_on_top(compact);
    let Ok(Some(m)) = w.current_monitor() else { return };
    let s = m.scale_factor();
    let area = m.work_area();
    let (pw, ph) = ((size.0 * s) as i32, (size.1 * s) as i32);
    let old = w.outer_position().ok().zip(w.outer_size().ok());
    let pos = match old {
        // Growing or shrinking in place keeps the bar where the user (or a dodge) put it.
        Some((p, o)) if was && compact => {
            let top_half = p.y + (o.height as i32) / 2 < area.position.y + area.size.height as i32 / 2;
            PhysicalPosition::new(p.x, if top_half { p.y } else { p.y + o.height as i32 - ph })
        }
        _ => {
            let x = area.position.x + (area.size.width as i32 - pw) / 2;
            let free = area.size.height as i32 - ph;
            PhysicalPosition::new(x, area.position.y + if compact || size == LISTEN { (18.0 * s) as i32 } else { free / 2 })
        }
    };
    let _ = w.set_size(LogicalSize::new(size.0, size.1));
    let _ = w.set_position(pos);
}

fn show_home(app: &AppHandle) {
    shape(app, HOME, false);
    if let Some(w) = window(app) {
        let _ = w.show();
        let _ = w.unminimize();
        let _ = w.set_focus();
        let _ = w.emit("view", "home");
    }
    app.state::<Engine>().prewarm();
}

fn on_event(app: &AppHandle, e: Event) {
    // The page hears first, so it is already redrawing when the window changes size.
    let _ = app.emit("engine", &e);
    match &e {
        Event::Started { .. } => {
            shape(app, PILL, true);
            if let Some(w) = window(app) {
                let _ = w.show();
            }
        }
        Event::Approval { .. } => shape(app, ASK, true),
        Event::State { state } if *state != "approval" => {
            let tall = window(app).and_then(|w| Some(w.outer_size().ok()?.height as f64 / w.scale_factor().ok()?)).unwrap_or(0.0);
            if app.state::<Compact>().0.load(SeqCst) && tall > PILL.1 + 4.0 {
                shape(app, PILL, true);
            }
        }
        // A reply of more than two lines needs the taller window.
        Event::Finished { message, .. } => shape(app, if message.chars().count() > 90 { ASK } else { PILL }, true),
        _ => {}
    }
}

#[tauri::command]
fn snapshot(engine: State<Engine>) -> Snapshot {
    let c = engine.config();
    Snapshot {
        presets: PRESETS,
        connected: PRESETS.iter().map(|p| (p.id, p.local || !config::key(p.id).is_empty())).collect(),
        hotkey: "Ctrl Shift Space",
        key_store: sys::KEY_STORE,
        running: engine.running(),
        voice: engine.voice_on(),
        voice_ready: c.speech().is_ok(),
        config: c,
    }
}

#[tauri::command]
fn save_config(engine: State<Engine>, config: Config) -> Res<()> {
    config.save().map_err(|e| e.to_string())?;
    engine.set_config(config);
    Ok(())
}

/// Checks a key by listing models with it, and only stores it if that works.
#[tauri::command]
async fn connect(engine: State<'_, Engine>, provider: String, key: String) -> Res<Vec<String>> {
    let c = engine.config();
    let mut m = match c.endpoint(&provider) {
        Ok(m) => m,
        Err(e) if key.trim().is_empty() => return Err(e.to_string()),
        Err(_) => {
            let p = provider::preset(&provider).ok_or("unknown provider")?;
            let base = c.bases.get(&provider).cloned().filter(|b| !b.is_empty()).unwrap_or(p.base.into());
            provider::Model { provider: provider.clone(), wire: p.wire, base, key: String::new(), name: String::new() }
        }
    };
    if !key.trim().is_empty() {
        m.key = key.trim().into();
    }
    let list = provider::list_models(&m).await.map_err(|e| e.to_string())?;
    if !key.trim().is_empty() {
        config::set_key(&provider, &key).map_err(|e| e.to_string())?;
    }
    Ok(list)
}

#[tauri::command]
fn disconnect(provider: String) -> Res<()> {
    config::set_key(&provider, "").map_err(|e| e.to_string())
}

#[tauri::command]
fn submit(engine: State<Engine>, text: String) {
    engine.submit(&text);
}

#[tauri::command]
fn stop(engine: State<Engine>) {
    engine.stop();
}

#[tauri::command]
fn pause(engine: State<Engine>, on: bool) {
    engine.pause(on);
}

#[tauri::command]
fn approve(engine: State<Engine>, yes: bool) {
    engine.approve(yes);
}

#[tauri::command]
fn voice(engine: State<Engine>, on: bool) {
    engine.set_voice(on);
}

#[tauri::command]
fn forget(engine: State<Engine>) {
    engine.forget();
}

/// Lets the status bar take the keyboard while the user types a correction, then hands it back.
#[tauri::command]
fn steering(app: AppHandle, on: bool) {
    let Some(w) = window(&app) else { return };
    if on {
        app.state::<Engine>().pause(true);
        let _ = w.set_focusable(true);
        let _ = w.set_focus();
    } else {
        if let Some(prev) = win::last_external() {
            win::activate(prev.hwnd);
        }
        let _ = w.set_focusable(false);
        app.state::<Engine>().pause(false);
    }
}

#[tauri::command]
fn home_layout(app: AppHandle, panel: bool, picker: bool, notice: bool, listening: bool) {
    if app.state::<Compact>().0.load(SeqCst) {
        return;
    }
    let size = if listening {
        LISTEN
    } else if panel {
        PANEL
    } else if picker {
        (HOME.0, 458.0)
    } else if notice {
        (HOME.0, HOME.1 + 74.0)
    } else {
        HOME
    };
    let Some(w) = window(&app) else { return };
    let Ok(scale) = w.scale_factor() else { return };
    let Ok(old) = w.outer_size() else { return };
    // Keep the prompt in place when its menu opens. Recenter only for full panels.
    if (old.width as f64 / scale - size.0).abs() > 1.0 {
        shape(&app, size, false);
    } else if (old.height as f64 / scale - size.1).abs() > 1.0 {
        let _ = w.set_size(LogicalSize::new(size.0, size.1));
        if let (Ok(Some(m)), Ok(pos)) = (w.current_monitor(), w.outer_position()) {
            let area = m.work_area();
            let bottom = area.position.y + area.size.height as i32;
            let y = (bottom - (size.1 * scale).ceil() as i32).max(area.position.y);
            if pos.y > y {
                let _ = w.set_position(PhysicalPosition::new(pos.x, y));
            }
        }
    }
}

#[tauri::command]
fn home(app: AppHandle) {
    show_home(&app);
}

#[tauri::command]
fn hide(app: AppHandle) {
    if let Some(w) = window(&app) {
        let _ = w.hide();
    }
}

/// Opens a provider's key page. Takes an id, not a URL, so the page can't open anything else.
#[tauri::command]
fn key_page(app: AppHandle, provider: String) -> Res<()> {
    let p = provider::preset(&provider).filter(|p| !p.key_url.is_empty()).ok_or("no key page")?;
    app.opener().open_url(p.key_url, None::<&str>).map_err(|e| e.to_string())
}

fn main() {
    win::dpi_aware();
    #[cfg_attr(not(target_os = "linux"), allow(unused_mut))]
    let mut context = tauri::generate_context!();
    // GTK won't make a fixed-size window shorter than 200 pixels. It has to start out
    // resizable, because the setting from here is applied again when the window appears.
    #[cfg(target_os = "linux")]
    context.config_mut().app.windows.iter_mut().for_each(|w| w.resizable = true);
    let app = tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _, _| show_home(app)))
        .plugin(tauri_plugin_opener::init())
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(|app, _, e| {
                    if e.state() != ShortcutState::Pressed {
                        return;
                    }
                    let shown = window(app).is_some_and(|w| w.is_visible().unwrap_or(false) && w.is_focused().unwrap_or(false));
                    if app.state::<Engine>().running() {
                        let _ = app.emit("view", "steer");
                    } else if shown {
                        hide(app.clone());
                    } else {
                        show_home(app);
                    }
                })
                .build(),
        )
        .manage(Compact(AtomicBool::new(false)))
        .invoke_handler(tauri::generate_handler![
            snapshot, save_config, connect, disconnect, submit, stop, pause, approve, voice, forget, steering, home, home_layout, hide, key_page
        ])
        .setup(|app| {
            let h = app.handle().clone();
            let rt = tauri::async_runtime::handle().inner().clone();
            let bar = app.handle().clone();
            win::set_mover(move |y| {
                let Some(w) = window(&bar) else { return };
                let (Ok(p), Ok(s)) = (w.outer_position(), w.scale_factor()) else { return };
                // The engine counts in points on a Mac, and in pixels everywhere else.
                let y = if cfg!(target_os = "macos") { (y as f64 * s) as i32 } else { y };
                let _ = w.set_position(PhysicalPosition::new(p.x, y));
            });
            // A Mac or Linux task may move to another desktop, and the pill should come along.
            #[cfg(not(windows))]
            if let Some(w) = window(app.handle()) {
                let _ = w.set_visible_on_all_workspaces(true);
            }
            app.manage(Engine::new(Config::load(), rt, move |e| on_event(&h, e)));

            let open = MenuItem::with_id(app, "open", "Open SkyShot", true, None::<&str>)?;
            let quit = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
            TrayIconBuilder::new()
                .icon(app.default_window_icon().expect("icon").clone())
                .tooltip("SkyShot")
                .menu(&Menu::with_items(app, &[&open, &quit])?)
                .show_menu_on_left_click(false)
                .on_menu_event(|app, e| match e.id.as_ref() {
                    "open" => show_home(app),
                    "quit" => app.exit(0),
                    _ => {}
                })
                .on_tray_icon_event(|t, e| {
                    if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = e {
                        show_home(t.app_handle());
                    }
                })
                .build(app)?;

            if let Err(e) = app.global_shortcut().register(HOTKEY) {
                eprintln!("{HOTKEY} is taken by another app: {e}");
            }
            show_home(app.handle());
            Ok(())
        })
        .on_window_event(|w, e| {
            if let WindowEvent::CloseRequested { api, .. } = e {
                api.prevent_close();
                let _ = w.hide();
            }
        })
        .build(context)
        .expect("failed to start SkyShot");
    app.run(|_app, _event| {
        #[cfg(target_os = "macos")]
        if let tauri::RunEvent::Reopen { .. } = _event {
            show_home(_app);
        }
    });
}
