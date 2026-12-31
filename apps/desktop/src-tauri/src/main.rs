#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod cursor;

use std::collections::BTreeMap;
use std::sync::Mutex;

use serde::Serialize;
use skyshot_engine::provider::{self, Preset, PRESETS};
use skyshot_engine::{chatgpt, config, local, sys, win, Config, Engine, Event};
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, LogicalSize, Manager, PhysicalPosition, State, WebviewWindow, WindowEvent};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};
use tauri_plugin_opener::OpenerExt;
use tauri_plugin_updater::{Update, UpdaterExt};

const HOTKEY: &str = "ctrl+shift+space";
/// The window is always this wide, so it never has to move sideways. Only what shows takes clicks.
const WIDTH: f64 = 380.0;

type Res<T> = Result<T, String>;

#[derive(Clone, Copy)]
struct Spot {
    /// Where the window was last put. Anywhere else means the user or a dodge moved it.
    y: i32,
    /// The edge that stays still as the window grows and shrinks: its bottom when `low`.
    edge: i32,
    low: bool,
}

struct Shown {
    /// What the page last asked to show, in points.
    size: (f64, f64),
    spot: Option<Spot>,
}

#[derive(Serialize)]
struct Snapshot {
    config: Config,
    presets: &'static [Preset],
    /// The model to suggest, for providers where one stands out.
    tested: BTreeMap<&'static str, &'static str>,
    connected: BTreeMap<&'static str, bool>,
    hotkey: &'static str,
    key_store: &'static str,
    version: String,
    running: bool,
    voice: bool,
    /// The service that turns speech into text. Empty when none is set up.
    voice_by: String,
    /// Whose ChatGPT plan is in use.
    account: String,
    /// The languages that can be understood on this computer, once fetched.
    languages: Vec<local::Language>,
    /// A task that was cut off when SkyShot closed.
    unfinished: Option<String>,
}

fn window(app: &AppHandle) -> Option<WebviewWindow> {
    app.get_webview_window("main")
}

/// Sizes the window. A hidden one starts at the top center; a visible one stays where the user
/// or a dodge put it, and grows away from the nearer edge. True when that is the lower one.
fn place(app: &AppHandle) -> bool {
    let Some(w) = window(app) else { return false };
    let shown = app.state::<Mutex<Shown>>();
    let mut shown = shown.lock().unwrap();
    let (width, height) = shown.size;
    let Ok(Some(m)) = w.current_monitor() else { return false };
    let s = m.scale_factor();
    let area = m.work_area();
    let (top, tall) = (area.position.y, area.size.height as i32);
    let (pw, ph) = ((WIDTH * s).round() as i32, (height * s).ceil() as i32);
    let old = w.outer_position().ok().zip(w.outer_size().ok()).filter(|_| w.is_visible().unwrap_or(false));
    let (x, spot) = match old {
        Some((p, o)) => {
            let spot = shown.spot.filter(|s| s.y == p.y).unwrap_or_else(|| {
                let low = p.y + o.height as i32 / 2 > top + tall / 2;
                Spot { y: p.y, edge: if low { p.y + o.height as i32 } else { p.y }, low }
            });
            let y = if spot.low { spot.edge - ph } else { spot.edge };
            (p.x, Spot { y: y.min(top + tall - ph).max(top), ..spot })
        }
        None => {
            let y = top + (4.0 * s) as i32;
            (area.position.x + (area.size.width as i32 - pw) / 2, Spot { y, edge: y, low: false })
        }
    };
    shown.spot = Some(spot);
    drop(shown);
    let pos = PhysicalPosition::new(x, spot.y);
    let _ = w.set_size(LogicalSize::new(WIDTH, height));
    if w.outer_position().ok() != Some(pos) {
        let _ = w.set_position(pos);
    }
    #[cfg(windows)]
    if let Ok(h) = w.hwnd() {
        let cut = ((WIDTH - width.min(WIDTH)) / 2.0 * s) as i32;
        win::clip(h.0 as isize, win::Rect { x: cut, y: 0, w: pw - 2 * cut, h: ph });
    }
    #[cfg(not(windows))]
    let _ = width;
    spot.low
}

fn show(app: &AppHandle) {
    if let Some(w) = window(app) {
        if !w.is_visible().unwrap_or(false) {
            place(app);
            let _ = w.show();
        }
    }
}

fn show_home(app: &AppHandle) {
    show(app);
    if let Some(w) = window(app) {
        let _ = w.set_focusable(true);
        let _ = w.unminimize();
        let _ = w.set_focus();
        let _ = w.emit("view", "home");
    }
    app.state::<Engine>().prewarm();
}

fn on_event(app: &AppHandle, e: Event) {
    // The page hears first, so it is already redrawing when the window changes.
    let _ = app.emit("engine", &e);
    match &e {
        Event::Started { .. } => {
            if let Some(w) = window(app) {
                let _ = w.set_focusable(false);
            }
            show(app);
            app.state::<cursor::Cursor>().ready();
        }
        // The user has the mouse now, or there's nothing left to do with it.
        Event::State { state: "yielded" | "paused" } | Event::Finished { .. } => app.state::<cursor::Cursor>().home(),
        // A question nobody can see would leave the task waiting for ever.
        Event::Approval { .. } => show(app),
        _ => {}
    }
}

#[tauri::command]
fn snapshot(app: AppHandle, engine: State<Engine>) -> Snapshot {
    let c = engine.config();
    Snapshot {
        presets: PRESETS,
        tested: provider::SUGGESTED.iter().copied().collect(),
        connected: PRESETS.iter().map(|p| (p.id, p.local || !config::key(p.id).is_empty())).collect(),
        hotkey: "Ctrl Shift Space",
        key_store: sys::KEY_STORE,
        version: app.package_info().version.to_string(),
        running: engine.running(),
        voice: engine.voice_on(),
        languages: local::languages(),
        voice_by: if c.hears_here() { local::ID.into() } else { c.speech().ok().and_then(|l| l.into_iter().next()).map(|m| m.provider).unwrap_or_default() },
        account: chatgpt::account(),
        unfinished: engine.unfinished(),
        config: c,
    }
}

#[tauri::command]
fn save_config(engine: State<Engine>, config: Config) -> Res<()> {
    config.save().map_err(|e| e.to_string())?;
    let listener = |c: &Config| (c.hears_here(), c.stt_provider.clone(), c.speech_lang.clone());
    let changed = listener(&engine.config()) != listener(&config);
    engine.set_config(config);
    if changed {
        restart_voice(&engine);
    }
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
        if provider == "nvidia" {
            m.name = c.models.get("nvidia").cloned().or(list.first().cloned()).unwrap_or_default();
            provider::check_key(&m).await.map_err(|e| e.to_string())?;
        }
        config::set_key(&provider, &key).map_err(|e| e.to_string())?;
    }
    Ok(list)
}

/// Signs in to ChatGPT in the user's browser. Gives back the models their plan can use.
#[tauri::command]
async fn sign_in(app: AppHandle, engine: State<'_, Engine>) -> Res<Vec<String>> {
    let done = chatgpt::sign_in(|page| Ok(app.opener().open_url(page, None::<&str>)?)).await;
    // The browser is in front now, whichever way it went.
    show_home(&app);
    done.map_err(|e| e.to_string())?;
    let m = engine.config().endpoint(chatgpt::ID).map_err(|e| e.to_string())?;
    provider::list_models(&m).await.map_err(|e| e.to_string())
}

#[tauri::command]
fn sign_in_cancel() {
    chatgpt::cancel();
}

#[tauri::command]
async fn disconnect(provider: String) -> Res<()> {
    if provider == chatgpt::ID {
        return chatgpt::sign_out().await.map_err(|e| e.to_string());
    }
    config::set_key(&provider, "").map_err(|e| e.to_string())
}

#[tauri::command]
fn submit(engine: State<Engine>, text: String) {
    engine.submit(&text);
}

/// Goes on with the task that was cut off, or drops it.
#[tauri::command]
fn pick_up(engine: State<Engine>, yes: bool) {
    engine.pick_up(yes);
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

/// Lets the bar take the keyboard while the user types, then gives it up. `back` returns it to
/// the app the user came from; without it, they have already clicked somewhere else.
#[tauri::command]
fn steering(app: AppHandle, on: bool, back: bool) {
    let Some(w) = window(&app) else { return };
    if on {
        app.state::<Engine>().pause(true);
        let _ = w.set_focusable(true);
        let _ = w.set_focus();
    } else {
        if let Some(prev) = back.then(win::last_external).flatten() {
            win::activate(prev.hwnd);
        }
        let _ = w.set_focusable(false);
        app.state::<Engine>().pause(false);
    }
}

#[tauri::command]
fn fit(app: AppHandle, width: f64, height: f64) -> bool {
    app.state::<Mutex<Shown>>().lock().unwrap().size = (width, height);
    place(&app)
}

#[tauri::command]
fn hide(app: AppHandle) {
    if let Some(w) = window(&app) {
        let _ = w.hide();
    }
}

/// Switches to understanding `lang` on this computer, and downloads it first if need be.
#[tauri::command]
async fn speech_get(app: AppHandle, engine: State<'_, Engine>, lang: String) -> Res<()> {
    let shown = std::sync::atomic::AtomicU64::new(u64::MAX);
    local::install(&lang, |percent| {
        if shown.swap(percent, std::sync::atomic::Ordering::Relaxed) != percent {
            let _ = app.emit("speech", percent);
        }
    })
    .await
    .map_err(|e| e.to_string())?;
    // They asked for it, so it takes over from the service picked before.
    listen_with(&engine, local::ID, Some(lang))?;
    restart_voice(&engine);
    Ok(())
}

#[tauri::command]
fn speech_cancel() {
    local::cancel();
}

#[tauri::command]
async fn speech_remove(engine: State<'_, Engine>, lang: String) -> Res<()> {
    let on = engine.voice_on();
    engine.set_voice(false);
    // Its files are in use until the listening thread has let go of them.
    let mut done = local::remove(&lang);
    for _ in 0..20 {
        if done.is_ok() {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(150)).await;
        done = local::remove(&lang);
    }
    if done.is_ok() && engine.config().stt_provider == local::ID && !local::installed(&engine.config().speech_lang) {
        listen_with(&engine, "", None)?;
    }
    if on && (engine.config().hears_here() || engine.config().speech().is_ok()) {
        engine.set_voice(true);
    }
    done.map_err(|e| e.to_string())
}

fn listen_with(engine: &Engine, id: &str, lang: Option<String>) -> Res<()> {
    let c = engine.config();
    let c = Config { stt_provider: id.into(), stt_model: String::new(), speech_lang: lang.unwrap_or(c.speech_lang.clone()), ..c };
    c.save().map_err(|e| e.to_string())?;
    engine.set_config(c);
    Ok(())
}

fn restart_voice(engine: &Engine) {
    if engine.voice_on() {
        engine.set_voice(false);
        engine.set_voice(true);
    }
}

/// Opens a provider's key page. Takes an id, not a URL, so the page can't open anything else.
#[tauri::command]
fn key_page(app: AppHandle, provider: String) -> Res<()> {
    let p = provider::preset(&provider).filter(|p| !p.key_url.is_empty()).ok_or("no key page")?;
    app.opener().open_url(p.key_url, None::<&str>).map_err(|e| e.to_string())
}

/// The newer version found, kept until the user asks for it.
#[derive(Default)]
struct Found(tokio::sync::Mutex<Option<Update>>);

/// Looks for a newer SkyShot. Gives back its version, or nothing when this is the newest.
#[tauri::command]
async fn update_check(app: AppHandle, found: State<'_, Found>) -> Res<Option<String>> {
    let updater = app.updater().map_err(|e| e.to_string())?;
    let news = updater.check().await.map_err(|_| "Couldn't look for updates. Check your connection.".to_string())?;
    let version = news.as_ref().map(|u| u.version.clone());
    *found.0.lock().await = news;
    Ok(version)
}

/// Downloads the newer version, checks its signature, installs it and starts it.
#[tauri::command]
async fn update_install(app: AppHandle, engine: State<'_, Engine>, found: State<'_, Found>) -> Res<()> {
    // A package manager put it there, so a package manager should replace it.
    if cfg!(target_os = "linux") && std::env::var_os("APPIMAGE").is_none() {
        return app.opener().open_url("https://github.com/harshsinghsv/skyshot/releases/latest", None::<&str>).map_err(|e| e.to_string());
    }
    let update = found.0.lock().await;
    let update = update.as_ref().ok_or("There is no update to install.")?;
    let (mut have, mut shown) = (0u64, 101);
    let page = app.clone();
    let file = update
        .download(
            move |n, total| {
                have += n as u64;
                let percent = total.filter(|t| *t > 0).map_or(0, |t| (have * 100 / t).min(100));
                if percent != shown {
                    shown = percent;
                    let _ = page.emit("update", percent);
                }
            },
            || {},
        )
        .await
        .map_err(|e| match e {
            tauri_plugin_updater::Error::Minisign(_) | tauri_plugin_updater::Error::SignatureUtf8(_) => "That download isn't a genuine SkyShot, so it wasn't installed.".to_string(),
            _ => "The download didn't finish. Try again.".to_string(),
        })?;
    // The download can take a while, and a task may have started in the meantime.
    if engine.running() {
        return Err("SkyShot is working. Update when it's done.".into());
    }
    // On Windows this closes SkyShot, and the setup opens the new one.
    update.install(file).map_err(|e| format!("Couldn't install the update: {e}"))?;
    app.restart();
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
        .plugin(tauri_plugin_updater::Builder::new().build())
        .manage(Found::default())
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
        .manage(Mutex::new(Shown { size: (160.0, 112.0), spot: None }))
        .invoke_handler(tauri::generate_handler![
            snapshot, save_config, connect, sign_in, sign_in_cancel, disconnect, submit, pick_up, stop, pause, approve, voice, forget, steering, fit, hide, key_page, speech_get, speech_cancel, speech_remove, update_check,
            update_install
        ])
        .setup(|app| {
            let h = app.handle().clone();
            let rt = tauri::async_runtime::handle().inner().clone();
            std::thread::spawn(local::tidy);
            let bar = app.handle().clone();
            win::set_mover(move |y| {
                let Some(w) = window(&bar) else { return };
                let (Ok(p), Ok(s)) = (w.outer_position(), w.scale_factor()) else { return };
                // The engine counts in points on a Mac, and in pixels everywhere else.
                let y = if cfg!(target_os = "macos") { (y as f64 * s) as i32 } else { y };
                let _ = w.set_position(PhysicalPosition::new(p.x, y));
            });
            #[cfg(windows)]
            if let Some(h) = window(app.handle()).and_then(|w| w.hwnd().ok()) {
                win::bare(h.0 as isize);
            }
            // A Mac or Linux task may move to another desktop, and the pill should come along.
            #[cfg(not(windows))]
            if let Some(w) = window(app.handle()) {
                let _ = w.set_visible_on_all_workspaces(true);
            }
            let cursor = cursor::Cursor::new(app.handle().clone());
            win::set_pointer(cursor.clone());
            app.manage(cursor);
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
