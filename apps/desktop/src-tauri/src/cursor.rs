//! SkyShot's own cursor. It flies out of the logo to wherever the next click goes, stays there
//! while the task runs, and goes home when it's over or when the user takes the mouse.
//!
//! It is a small window that lets every click through. The real mouse still does the clicking.

use std::sync::atomic::{AtomicU64, Ordering::SeqCst};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use skyshot_engine::win::{self, Pointer, Rect, POINTER_TITLE};
use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder};

/// Where the tip is in the window, in points. Must match cursor.html.
const TIP: (f64, f64) = (22.0, 20.0);
/// Where the tip of the one in the logo is, from the corner of the bar's window and what it shows.
const HOME: (f64, f64) = (20.0, 26.5);
/// How long the sparks of a click are up.
const SPARKS: Duration = Duration::from_millis(320);

type Spot = (f64, f64);

#[derive(Default)]
struct Now {
    /// Where the tip is. Nowhere while it's in the logo.
    at: Option<Spot>,
    scale: f64,
    tapped: Option<Instant>,
}

#[derive(Clone)]
pub struct Cursor {
    app: AppHandle,
    now: Arc<Mutex<Now>>,
    /// Goes up with every flight, so that a newer one ends the one before.
    flight: Arc<AtomicU64>,
}

impl Cursor {
    pub fn new(app: AppHandle) -> Self {
        Self { app, now: Arc::default(), flight: Arc::default() }
    }

    fn window(&self) -> Option<WebviewWindow> {
        self.app.get_webview_window("cursor")
    }

    /// Makes its window, when the first task starts. Nothing waits for it.
    pub fn ready(&self) {
        if self.window().is_some() || !win::composited() {
            return;
        }
        let app = self.app.clone();
        std::thread::spawn(move || {
            let made = WebviewWindowBuilder::new(&app, "cursor", WebviewUrl::App("cursor.html".into()))
                .title(POINTER_TITLE)
                .inner_size(64.0, 64.0)
                .decorations(false)
                .transparent(true)
                .shadow(false)
                // GTK won't make a fixed-size window this small.
                .resizable(cfg!(target_os = "linux"))
                .always_on_top(true)
                .visible_on_all_workspaces(cfg!(not(windows)))
                .skip_taskbar(true)
                .focusable(false)
                .focused(false)
                .visible(false)
                .build();
            match made {
                Ok(w) => {
                    #[cfg(not(target_os = "linux"))]
                    let _ = w.set_ignore_cursor_events(true);
                    #[cfg(windows)]
                    if let Ok(h) = w.hwnd().map(|h| h.0 as isize) {
                        let _ = w.run_on_main_thread(move || win::ghost(h));
                    }
                }
                Err(e) => eprintln!("no cursor to show: {e}"),
            }
        });
    }

    /// Pixels per point there. A Mac counts in points already.
    fn scale(&self, at: Spot) -> f64 {
        if cfg!(target_os = "macos") {
            return 1.0;
        }
        let all = self.app.available_monitors().unwrap_or_default();
        let here = all.iter().find(|m| {
            let (p, s) = (m.position(), m.size());
            at.0 >= p.x as f64 && at.1 >= p.y as f64 && at.0 < p.x as f64 + s.width as f64 && at.1 < p.y as f64 + s.height as f64
        });
        here.or(all.first()).map_or(1.0, |m| m.scale_factor())
    }

    /// Where the cursor in the logo is, if the bar is up.
    fn home_at(&self) -> Option<Spot> {
        let bar = crate::window(&self.app).filter(|w| w.is_visible().unwrap_or(false))?;
        let (p, s) = (bar.outer_position().ok()?, bar.scale_factor().ok()?);
        let shown = self.app.state::<Mutex<crate::Shown>>().lock().unwrap().size.0.min(crate::WIDTH);
        let (x, y) = ((crate::WIDTH - shown) / 2.0 + 14.0 + HOME.0, HOME.1);
        Some(if cfg!(target_os = "macos") { (p.x as f64 / s + x, p.y as f64 / s + y) } else { (p.x as f64 + x * s, p.y as f64 + y * s) })
    }

    fn put(&self, w: &WebviewWindow, at: Spot, scale: f64) {
        let (x, y) = (at.0 - TIP.0 * scale, at.1 - TIP.1 * scale);
        #[cfg(windows)]
        if let Ok(h) = w.hwnd() {
            win::put(h.0 as isize, x.round() as i32, y.round() as i32);
        }
        #[cfg(target_os = "macos")]
        let _ = w.set_position(tauri::LogicalPosition::new(x, y));
        #[cfg(target_os = "linux")]
        let _ = w.set_position(tauri::PhysicalPosition::new(x.round() as i32, y.round() as i32));
    }

    fn show(&self, w: &WebviewWindow, on: bool) {
        // The usual way would take the keyboard from the app that is being typed into.
        #[cfg(windows)]
        if let Ok(h) = w.hwnd() {
            win::appear(h.0 as isize, on);
        }
        #[cfg(target_os = "macos")]
        let _ = if on { w.show() } else { w.hide() };
        // When a window goes away here, the one being typed into can lose the keyboard. So it
        // stays up once it has been shown, and only what's in it goes.
        #[cfg(target_os = "linux")]
        {
            // It starts out at its full size. Growing while it leaves the logo can get stuck here.
            let _ = w.eval(format!("document.body.className = 'still{}'", if on { "" } else { " gone" }));
            if on && !w.is_visible().unwrap_or(false) {
                let _ = w.show();
                // GTK has nothing to set this on until the window is up, and asking sooner ends the app.
                let _ = w.set_ignore_cursor_events(true);
            }
        }
    }

    /// Flies there. True when it arrived.
    fn travel(&self, flight: u64, to: Spot, go: &dyn Fn() -> bool) -> bool {
        let Some(w) = self.window() else { return false };
        let out = self.now.lock().unwrap().at;
        let scale = self.scale(to);
        let from = out.or_else(|| self.home_at()).unwrap_or(to);
        let (dx, dy) = (to.0 - from.0, to.1 - from.1);
        let far = dx.hypot(dy) / scale;
        if far < 2.0 && out.is_some() {
            return true;
        }
        let set = |at: Spot, scale: f64| {
            // Whoever comes after this one has the last word.
            let mut now = self.now.lock().unwrap();
            let mine = self.flight.load(SeqCst) == flight;
            if mine {
                (now.at, now.scale) = (Some(at), scale);
                self.put(&w, at, scale);
            }
            mine
        };
        if out.is_none() {
            if !set(from, self.scale(from)) {
                return false;
            }
            self.show(&w, true);
            let _ = w.eval("document.body.classList.remove('small')");
            let _ = self.app.emit_to("main", "cursor", true);
        }
        // Long enough to follow with the eye, short enough not to hold anything up.
        let time = (80.0 + far * 0.13).min(if out.is_none() { 320.0 } else { 240.0 });
        let t0 = Instant::now();
        loop {
            let t = (t0.elapsed().as_secs_f64() * 1000.0 / time).min(1.0);
            let part = t * t * (3.0 - 2.0 * t);
            // A slight curve, the way a hand moves.
            let bend = (std::f64::consts::PI * part).sin() * 0.07;
            if !go() || !set((from.0 + dx * part - dy * bend, from.1 + dy * part + dx * bend), scale) {
                return false;
            }
            if t >= 1.0 {
                return true;
            }
            std::thread::sleep(Duration::from_millis(7));
        }
    }

    /// Goes back into the logo.
    pub fn home(&self) {
        let flight = self.flight.fetch_add(1, SeqCst) + 1;
        if self.now.lock().unwrap().at.is_none() {
            return;
        }
        let me = self.clone();
        std::thread::spawn(move || {
            // The bar may be changing its size just now.
            std::thread::sleep(Duration::from_millis(60));
            if let Some(w) = me.window() {
                let _ = w.eval("document.body.classList.add('small')");
            }
            if let Some(to) = me.home_at() {
                me.travel(flight, to, &|| true);
            }
            let mut now = me.now.lock().unwrap();
            if me.flight.load(SeqCst) != flight {
                return;
            }
            now.at = None;
            let _ = me.app.emit_to("main", "cursor", false);
            if let Some(w) = me.window() {
                me.show(&w, false);
            }
        });
    }
}

impl Pointer for Cursor {
    fn fly(&self, x: i32, y: i32, go: &dyn Fn() -> bool) {
        let flight = self.flight.fetch_add(1, SeqCst) + 1;
        self.travel(flight, (x as f64, y as f64), go);
    }

    fn lead(&self, x: i32, y: i32) {
        let at = (x as f64, y as f64);
        let mut now = self.now.lock().unwrap();
        if let (true, Some(w)) = (now.at.is_some(), self.window()) {
            now.at = Some(at);
            self.put(&w, at, now.scale);
        }
    }

    fn tap(&self) {
        let mut now = self.now.lock().unwrap();
        if let (true, Some(w)) = (now.at.is_some(), self.window()) {
            now.tapped = Some(Instant::now());
            let _ = w.eval("(c=>{c.remove('tap');void document.body.offsetWidth;c.add('tap')})(document.body.classList)");
        }
    }

    fn covers(&self) -> Vec<Rect> {
        // Pictures on a Mac leave it out.
        if cfg!(target_os = "macos") {
            return Vec::new();
        }
        let now = self.now.lock().unwrap();
        let Some((x, y)) = now.at else { return Vec::new() };
        let rect = |left: f64, size: f64| {
            let s = now.scale;
            Rect { x: (x - left * s) as i32, y: (y - left * s) as i32, w: (size * s) as i32, h: (size * s) as i32 }
        };
        // With its shadow.
        let mut all = vec![rect(6.0, 44.0)];
        if now.tapped.is_some_and(|t| t.elapsed() < SPARKS) {
            all.push(rect(20.0, 38.0));
        }
        all
    }

    fn unseen(&self, on: bool) {
        #[cfg(windows)]
        if self.now.lock().unwrap().at.is_some() || !on {
            if let Some(h) = self.window().and_then(|w| w.hwnd().ok()) {
                win::unseen(h.0 as isize, on);
            }
        }
        #[cfg(not(windows))]
        let _ = on;
    }
}
