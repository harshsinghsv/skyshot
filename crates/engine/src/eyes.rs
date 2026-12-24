//! Reads the UI as a numbered list of controls through Windows UI Automation.
//!
//! Every property arrives in one cached cross-process query instead of a call per
//! property, and the live elements are kept so a click re-checks where its target is
//! *now*, not where it was when the model looked.

use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::mpsc::{channel, Sender};
use std::sync::Arc;
use std::time::Duration;

use uiautomation::patterns::UIPatternType;
use uiautomation::types::{ControlType, Handle, Point, TreeScope, UIProperty};
use uiautomation::variants::Variant;
use uiautomation::{UIAutomation, UIElement};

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
    Focused { tx: Sender<Option<El>> },
}

pub struct Eyes {
    tx: parking_lot::Mutex<Sender<Req>>,
    busy: Arc<AtomicBool>,
}

const INTERACTIVE: &[ControlType] = &[
    ControlType::Button,
    ControlType::Edit,
    ControlType::Hyperlink,
    ControlType::ListItem,
    ControlType::MenuItem,
    ControlType::CheckBox,
    ControlType::ComboBox,
    ControlType::RadioButton,
    ControlType::TabItem,
    ControlType::TreeItem,
    ControlType::Document,
    ControlType::Slider,
    ControlType::SplitButton,
    ControlType::DataItem,
    ControlType::Spinner,
];

const PROPS: &[UIProperty] = &[
    UIProperty::Name,
    UIProperty::ControlType,
    UIProperty::BoundingRectangle,
    UIProperty::IsEnabled,
    UIProperty::HasKeyboardFocus,
    UIProperty::IsPassword,
    UIProperty::ValueValue,
];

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
                let Ok(uia) = UIAutomation::new() else { return };
                let mut live: Vec<(El, UIElement)> = Vec::new();
                for req in rx {
                    match req {
                        Req::Snap { roots, area, text, tx } => {
                            live = snapshot(&uia, &roots, area, text).unwrap_or_default();
                            // Free before replying, or an immediate second look would be turned away.
                            flag.store(false, SeqCst);
                            let _ = tx.send(live.iter().map(|(e, _)| e.clone()).collect());
                        }
                        Req::Locate { id, tx } => {
                            let _ = tx.send(live.iter().find(|(e, _)| e.id == id).and_then(|(e, u)| {
                                let r = u.get_bounding_rectangle().ok()?;
                                let mut el = e.clone();
                                el.rect = rect(&r);
                                (el.rect.w > 0 && el.rect.h > 0)
                                    .then(|| Located { el, offscreen: u.is_offscreen().unwrap_or(false) })
                            }));
                        }
                        Req::At { x, y, tx } => {
                            let _ = tx.send(uia.element_from_point(Point::new(x, y)).ok().map(|u| describe(&u)));
                        }
                        Req::Focused { tx } => {
                            let _ = tx.send(uia.get_focused_element().ok().map(|u| describe(&u)));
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

    pub fn focused(&self) -> Option<El> {
        self.ask(250, |tx| Req::Focused { tx }).flatten()
    }
}

fn rect(r: &uiautomation::types::Rect) -> Rect {
    Rect { x: r.get_left(), y: r.get_top(), w: r.get_width(), h: r.get_height() }
}

fn describe(u: &UIElement) -> El {
    El {
        id: 0,
        kind: u.get_control_type().map(|c| format!("{c:?}")).unwrap_or_default(),
        name: clip(&u.get_name().unwrap_or_default(), 80),
        value: String::new(),
        rect: u.get_bounding_rectangle().map(|r| rect(&r)).unwrap_or_default(),
        focused: false,
        enabled: true,
        password: u.is_password().unwrap_or(false),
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

fn snapshot(uia: &UIAutomation, roots: &[isize], area: Rect, text: bool) -> uiautomation::Result<Vec<(El, UIElement)>> {
    let cache = uia.create_cache_request()?;
    for p in PROPS {
        cache.add_property(*p)?;
    }
    cache.add_pattern(UIPatternType::Value)?;

    let of_kind = |k: ControlType| uia.create_property_condition(UIProperty::ControlType, Variant::from(k as i32), None);
    let mut kinds = of_kind(INTERACTIVE[0])?;
    for k in &INTERACTIVE[1..] {
        kinds = uia.create_or_condition(kinds, of_kind(*k)?)?;
    }
    if text {
        kinds = uia.create_or_condition(kinds, of_kind(ControlType::Text)?)?;
    }
    let visible = uia.create_property_condition(UIProperty::IsOffscreen, Variant::from(false), None)?;
    let cond = uia.create_and_condition(visible, kinds)?;

    let mut out: Vec<(El, UIElement)> = Vec::new();
    let mut texts = 0;
    for &root in roots {
        let Ok(root) = uia.element_from_handle(Handle::from(root)) else { continue };
        let Ok(found) = root.find_all_build_cache(TreeScope::Descendants, &cond, &cache) else { continue };
        for u in found {
            if out.len() >= MAX_ELEMENTS {
                break;
            }
            let Ok(r) = u.get_cached_bounding_rectangle() else { continue };
            let Some(r) = rect(&r).intersect(&area).filter(|r| r.w > 3 && r.h > 3) else { continue };
            let kind = u.get_cached_control_type().map(|c| format!("{c:?}")).unwrap_or_default();
            let name = clip(&u.get_cached_name().unwrap_or_default(), 80);
            let is_text = kind == "Text";
            if is_text {
                if name.chars().count() < 2 || texts >= MAX_TEXT {
                    continue;
                }
                texts += 1;
            }
            let password = u.is_cached_password().unwrap_or(false);
            let value = if password {
                "(hidden)".into()
            } else {
                u.get_cached_property_value(UIProperty::ValueValue)
                    .and_then(|v| v.get_string())
                    .map(|v| clip(&v, 100))
                    .unwrap_or_default()
            };
            let typed = matches!(kind.as_str(), "Edit" | "Document" | "ComboBox");
            if name.is_empty() && value.is_empty() && !typed {
                continue;
            }
            // A link and the text inside it are one target, not two.
            if out.iter().rev().take(6).any(|(e, _)| e.name == name && e.rect.contains(r.center().0, r.center().1) && !typed) {
                continue;
            }
            let el = El {
                id: out.len() as u32 + 1,
                value: if value == name { String::new() } else { value },
                kind,
                name,
                rect: r,
                focused: u.has_cached_keyboard_focus().unwrap_or(false),
                enabled: u.is_cached_enabled().unwrap_or(true),
                password,
            };
            out.push((el, u));
        }
    }
    Ok(out)
}
