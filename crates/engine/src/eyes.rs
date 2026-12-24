//! Reads the UI as a numbered list of controls through the system's accessibility service:
//! UI Automation on Windows, AXUIElement on macOS, AT-SPI on Linux.
//!
//! The live elements are kept so a click re-checks where its target is
//! *now*, not where it was when the model looked.

use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::mpsc::{channel, Sender};
use std::sync::Arc;
use std::time::Duration;


use crate::sys::eyes::Backend;
use crate::win::Rect;

const MAX_ELEMENTS: usize = 140;
const MAX_TEXT: usize = 60;

#[derive(Debug, Clone, Default)]
pub struct El {
    pub id: u32,
    pub kind: String,
    pub name: String,
    pub value: String,
    pub rect: Rect,
    pub focused: bool,
    pub enabled: bool,
    pub password: bool,
}

#[derive(Debug, Clone, Default)]
pub struct Located {
    pub el: El,
    pub offscreen: bool,
}

enum Req {
    Snap { roots: Vec<isize>, area: Rect, text: bool, tx: Sender<Vec<El>> },
    Locate { id: u32, tx: Sender<Option<Located>> },
    At { x: i32, y: i32, tx: Sender<Option<El>> },
    Holds { text: String, tx: Sender<Option<bool>> },
    Typed { tx: Sender<Option<String>> },
    Focused { tx: Sender<Option<El>> },
}

pub struct Eyes {
    tx: parking_lot::Mutex<Sender<Req>>,
    busy: Arc<AtomicBool>,
}

impl Default for Eyes {
    fn default() -> Self {
        Self::new()
    }
}

impl Eyes {
    pub fn new() -> Self {
        let (tx, rx) = channel::<Req>();
        let busy = Arc::new(AtomicBool::new(false));
        let flag = busy.clone();
        std::thread::Builder::new()
            .name("skyshot-eyes".into())
            .spawn(move || {
                let Some(eyes) = Backend::new() else { return };
                let mut live = Vec::new();
                for req in rx {
                    match req {
                        Req::Snap { roots, area, text, tx } => {
                            let mut found = Found::default();
                            eyes.snap(&roots, area, text, &mut found);
                            live = found.0;
                            // Free before replying, or an immediate second look would be turned away.
                            flag.store(false, SeqCst);
                            let _ = tx.send(live.iter().map(|(e, _)| e.clone()).collect());
                        }
                        Req::Locate { id, tx } => {
                            let _ = tx.send(live.iter().find(|(e, _)| e.id == id).and_then(|(e, node)| {
                                let (rect, offscreen) = eyes.place(node)?;
                                (rect.w > 0 && rect.h > 0).then(|| Located { el: El { rect, ..e.clone() }, offscreen })
                            }));
                        }
                        Req::At { x, y, tx } => {
                            let _ = tx.send(eyes.at(x, y).map(El::short));
                        }
                        Req::Holds { text, tx } => {
                            let value = eyes.typed().filter(|v| !v.is_empty());
                            let _ = tx.send(value.map(|v| letters(&v).contains(&letters(&text))));
                        }
                        Req::Typed { tx } => {
                            let _ = tx.send(eyes.typed());
                        }
                        Req::Focused { tx } => {
                            let _ = tx.send(eyes.focused().map(El::short));
                        }
                    }
                }
            })
            .expect("spawn eyes thread");
        Self { tx: parking_lot::Mutex::new(tx), busy }
    }

    fn ask<T>(&self, timeout: u64, make: impl FnOnce(Sender<T>) -> Req) -> Option<T> {
        let (tx, rx) = channel();
        self.tx.lock().send(make(tx)).ok()?;
        rx.recv_timeout(Duration::from_millis(timeout)).ok()
    }

    /// `None` means the app was too slow to answer; the caller carries on with pixels.
    pub fn snap(&self, roots: Vec<isize>, area: Rect, text: bool) -> Option<Vec<El>> {
        if self.busy.swap(true, SeqCst) {
            return None;
        }
        self.ask(1200, |tx| Req::Snap { roots, area, text, tx })
    }

    pub fn locate(&self, id: u32) -> Option<Located> {
        self.ask(600, |tx| Req::Locate { id, tx }).flatten()
    }

    pub fn at(&self, x: i32, y: i32) -> Option<El> {
        self.ask(250, |tx| Req::At { x, y, tx }).flatten()
    }

    /// Whether the focused field contains `text`, going by letters and digits only, because
    /// apps add their own spacing and punctuation. `None` if it can't be read.
    pub fn holds(&self, text: &str) -> Option<bool> {
        self.ask(300, |tx| Req::Holds { text: text.into(), tx }).flatten()
    }

    /// What the focused field says now. `None` if it isn't a field, or can't be read.
    pub fn typed(&self) -> Option<String> {
        self.ask(300, |tx| Req::Typed { tx }).flatten()
    }

    pub fn focused(&self) -> Option<El> {
        self.ask(250, |tx| Req::Focused { tx }).flatten()
    }
}

fn letters(s: &str) -> String {
    s.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

impl El {
    fn short(mut self) -> Self {
        self.name = clip(&self.name, 80);
        self
    }
}

/// The numbered list being built, with each system's own handle to the live control.
pub struct Found<N>(pub Vec<(El, N)>);

impl<N> Default for Found<N> {
    fn default() -> Self {
        Self(Vec::new())
    }
}

impl<N> Found<N> {
    pub fn full(&self) -> bool {
        self.0.len() >= MAX_ELEMENTS
    }

    /// Adds a control if it's worth showing to the model, and numbers it.
    pub fn add(&mut self, mut el: El, node: N) {
        if self.full() || el.rect.w <= 3 || el.rect.h <= 3 {
            return;
        }
        el.name = clip(&el.name, 80);
        el.value = if el.password { "(hidden)".into() } else { clip(&el.value, 100) };
        if el.kind == "Text" && (el.name.chars().count() < 2 || self.0.iter().filter(|(e, _)| e.kind == "Text").count() >= MAX_TEXT) {
            return;
        }
        let typed = matches!(el.kind.as_str(), "Edit" | "Document" | "ComboBox");
        if el.name.is_empty() && el.value.is_empty() && !typed {
            return;
        }
        // A link and the text inside it are one target, not two.
        let (x, y) = el.rect.center();
        if !typed && self.0.iter().rev().take(6).any(|(e, _)| e.name == el.name && e.rect.contains(x, y)) {
            return;
        }
        if el.value == el.name {
            el.value.clear();
        }
        el.id = self.0.len() as u32 + 1;
        self.0.push((el, node));
    }
}

pub fn clip(s: &str, n: usize) -> String {
    let s = s.split_whitespace().collect::<Vec<_>>().join(" ");
    if s.chars().count() <= n {
        s
    } else {
        s.chars().take(n - 1).chain(['…']).collect()
    }
}
