//! The accessibility tree. Each element's attributes are fetched in one round trip.

use std::time::{Duration, Instant};

use super::ffi::*;
use super::win;
use crate::eyes::{El, Found};
use crate::win::Rect;

/// Looking stops here, with whatever was found, rather than keep the user waiting.
const BUDGET: Duration = Duration::from_millis(900);
const MAX_NODES: usize = 5000;

const ATTRS: [&str; 11] = [
    "AXRole", "AXSubrole", "AXTitle", "AXDescription", "AXValue", "AXPosition", "AXSize", "AXEnabled", "AXFocused", "AXChildren", "AXPlaceholderValue",
];

pub struct Backend {
    system: Cf,
    attrs: Cf,
}

struct Node {
    role: String,
    subrole: String,
    title: String,
    value: Cf,
    rect: Rect,
    enabled: bool,
    focused: bool,
    children: Vec<Cf>,
}

impl Backend {
    pub fn new() -> Option<Self> {
        let system = Cf(unsafe { AXUIElementCreateSystemWide() });
        unsafe { AXUIElementSetMessagingTimeout(system.0, 0.4) };
        Some(Self { system, attrs: Cf::array(&ATTRS.map(Cf::str)) })
    }

    fn read(&self, el: &Cf) -> Option<Node> {
        let mut out: Ref = std::ptr::null();
        if unsafe { AXUIElementCopyMultipleAttributeValues(el.0, self.attrs.0, 0, &mut out) } != 0 {
            return None;
        }
        let v = Cf(out).some()?.list();
        if v.len() != ATTRS.len() {
            return None;
        }
        let text = |i: usize| v[i].text().unwrap_or_default();
        let (p, s) = (v[5].point().unwrap_or_default(), v[6].size().unwrap_or_default());
        Some(Node {
            role: text(0),
            subrole: text(1),
            title: [2, 3, 10].into_iter().map(text).find(|t| !t.trim().is_empty()).unwrap_or_default(),
            value: v[4].clone(),
            rect: win::rect(CGRect { origin: p, size: s }),
            enabled: v[7].truth().unwrap_or(true),
            focused: v[8].truth().unwrap_or(false),
            children: v[9].list(),
        })
    }

    pub fn snap(&self, roots: &[isize], area: Rect, text: bool, found: &mut Found<Cf>) {
        let t0 = Instant::now();
        let mut seen = 0;
        for &root in roots {
            let Some(w) = win::info(root) else { continue };
            let app = Cf(unsafe { AXUIElementCreateApplication(w.pid as i32) });
            unsafe { AXUIElementSetMessagingTimeout(app.0, 0.4) };
            // Electron and Chromium only build their tree when asked.
            app.set("AXManualAccessibility");
            if crate::apps::is_browser(&w.process) {
                app.set("AXEnhancedUserInterface");
            }
            let mut stack = Vec::new();
            if let Some(focus) = app.attr("AXFocusedWindow").or_else(|| app.attr("AXMainWindow")) {
                stack.push((focus, area, false));
            }
            if let Some(bar) = app.attr("AXMenuBar") {
                stack.push((bar, area, false));
            }
            while let Some((el, clip, inside)) = stack.pop() {
                seen += 1;
                if found.full() || seen > MAX_NODES || t0.elapsed() > BUDGET {
                    return;
                }
                let Some(n) = self.read(&el) else { continue };
                let has_size = n.rect.w > 0 && n.rect.h > 0;
                let visible = n.rect.intersect(&clip);
                // Rows scrolled out of view, and everything in them.
                if has_size && visible.is_none() {
                    continue;
                }
                let kind = kind(&n);
                let mut named = inside;
                if let (Some(kind), Some(r)) = (kind, visible) {
                    if kind != "Text" || (text && !inside) {
                        let mut e = describe(&n, kind);
                        e.rect = r;
                        // A row or a link is often named only by the text inside it.
                        if e.name.is_empty() && !matches!(kind, "Edit" | "ComboBox") {
                            e.name = self.label(&n.children, 2);
                        }
                        named = !e.name.is_empty() && kind != "ListItem";
                        found.add(e, el.clone());
                    }
                }
                // A closed menu's items are in the tree too, but not on screen.
                if n.role == "AXMenuBarItem" && !el.attr("AXSelected").and_then(|s| s.truth()).unwrap_or(false) {
                    continue;
                }
                let scrolls = matches!(n.role.as_str(), "AXScrollArea" | "AXWebArea" | "AXWindow" | "AXSheet");
                let clip = if scrolls { visible.unwrap_or(clip) } else { clip };
                stack.extend(n.children.into_iter().rev().map(|c| (c, clip, named)));
            }
        }
    }

    fn label(&self, children: &[Cf], depth: u32) -> String {
        for c in children.iter().take(6) {
            let Some(n) = self.read(c) else { continue };
            let t = if n.title.trim().is_empty() && n.role == "AXStaticText" { n.value.text().unwrap_or_default() } else { n.title.clone() };
            if !t.trim().is_empty() {
                return t;
            }
            if depth > 0 {
                let t = self.label(&n.children, depth - 1);
                if !t.is_empty() {
                    return t;
                }
            }
        }
        String::new()
    }

    /// Where the control is now, and whether it's scrolled out of view.
    pub fn place(&self, el: &Cf) -> Option<(Rect, bool)> {
        let r = self.read(el)?.rect;
        let window = el.attr("AXWindow").and_then(|w| self.read(&w)).map(|w| w.rect);
        let (x, y) = r.center();
        Some((r, window.is_some_and(|w| w.w > 0 && !w.contains(x, y))))
    }

    /// Asks the app to scroll it into view.
    pub fn reveal(&self, el: &Cf) -> bool {
        unsafe { AXUIElementPerformAction(el.0, Cf::str("AXScrollToVisible").0) == 0 }
    }

    pub fn at(&self, x: i32, y: i32) -> Option<El> {
        let mut out: Ref = std::ptr::null();
        let r = unsafe { AXUIElementCopyElementAtPosition(self.system.0, x as f32, y as f32, &mut out) };
        let el = Cf(out).some().filter(|_| r == 0)?;
        let n = self.read(&el)?;
        let mut e = describe(&n, kind(&n).unwrap_or("Pane"));
        if e.name.is_empty() {
            e.name = if n.role == "AXStaticText" { n.value.text().unwrap_or_default() } else { self.label(&n.children, 1) };
        }
        Some(e)
    }

    pub fn focused(&self) -> Option<El> {
        let n = self.read(&self.system.attr("AXFocusedUIElement")?)?;
        Some(describe(&n, kind(&n).unwrap_or("Pane")))
    }

    /// Text in the focused field. `None` if it isn't a field, is a password, or can't be read.
    pub fn typed(&self) -> Option<String> {
        let n = self.read(&self.system.attr("AXFocusedUIElement")?)?;
        if n.subrole == "AXSecureTextField" || !matches!(kind(&n), Some("Edit" | "ComboBox")) {
            return None;
        }
        n.value.text()
    }
}

fn describe(n: &Node, kind: &str) -> El {
    let own = n.value.text().or_else(|| match kind {
        "CheckBox" | "RadioButton" => n.value.number().or(n.value.truth().map(|b| b as i32 as f64)).map(|v| if v > 0.0 { "on".into() } else { "off".into() }),
        "Slider" | "Spinner" => n.value.number().map(|v| v.to_string()),
        _ => None,
    });
    let own = own.unwrap_or_default();
    El {
        id: 0,
        kind: kind.into(),
        name: if kind == "Text" && n.title.is_empty() { own.clone() } else { n.title.clone() },
        value: own,
        rect: n.rect,
        focused: n.focused,
        enabled: n.enabled,
        password: n.subrole == "AXSecureTextField",
        away: 0,
    }
}

/// The same names as on Windows, so the model and the safety rules see one vocabulary.
fn kind(n: &Node) -> Option<&'static str> {
    Some(match n.role.as_str() {
        "AXButton" | "AXMenuButton" | "AXDisclosureTriangle" => "Button",
        "AXTextField" | "AXTextArea" => "Edit",
        "AXPopUpButton" | "AXComboBox" => "ComboBox",
        "AXLink" => "Hyperlink",
        "AXCheckBox" => "CheckBox",
        "AXRadioButton" if n.subrole == "AXTabButton" => "TabItem",
        "AXRadioButton" => "RadioButton",
        "AXMenuItem" | "AXMenuBarItem" => "MenuItem",
        "AXRow" => "ListItem",
        "AXSlider" => "Slider",
        "AXIncrementor" => "Spinner",
        "AXStaticText" | "AXHeading" => "Text",
        // A picture with a label says something: the squares of a board often are one each.
        "AXImage" if !n.title.trim().is_empty() => "Text",
        _ => return None,
    })
}
