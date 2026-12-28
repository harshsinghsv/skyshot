//! Windows UI Automation. Every property arrives in one cached cross-process query
//! instead of a call per property.

use std::time::{Duration, Instant};

use uiautomation::patterns::{UIPatternType, UIScrollItemPattern, UIValuePattern};
use uiautomation::types::{ControlType, Handle, Point, TreeScope, UIProperty};
use uiautomation::variants::Variant;
use uiautomation::{UIAutomation, UIElement};

use crate::eyes::{El, Found};
use crate::win::Rect;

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
    UIProperty::RangeValueValue,
    UIProperty::ToggleToggleState,
    UIProperty::SelectionItemIsSelected,
];

/// Reading past what's in view takes as long as the page is big. Finding what's in view already
/// tells how big that is, so beyond this the rest is left for scrolling.
const SMALL_ENOUGH: Duration = Duration::from_millis(70);

pub struct Backend(UIAutomation);

impl Backend {
    pub fn new() -> Option<Self> {
        UIAutomation::new().ok().map(Self)
    }

    pub fn snap(&self, roots: &[isize], area: Rect, text: bool, found: &mut Found<UIElement>) {
        let _ = snapshot(&self.0, roots, area, text, found);
    }

    /// Where the control is now, and whether it's scrolled out of view.
    pub fn place(&self, u: &UIElement) -> Option<(Rect, bool)> {
        Some((rect(&u.get_bounding_rectangle().ok()?), u.is_offscreen().unwrap_or(false)))
    }

    /// Asks the app to scroll it into view.
    pub fn reveal(&self, u: &UIElement) -> bool {
        u.get_pattern::<UIScrollItemPattern>().and_then(|p| p.scroll_into_view()).is_ok()
    }

    pub fn at(&self, x: i32, y: i32) -> Option<El> {
        self.0.element_from_point(Point::new(x, y)).ok().map(|u| describe(&u))
    }

    pub fn focused(&self) -> Option<El> {
        self.0.get_focused_element().ok().map(|u| describe(&u))
    }

    /// Text in the focused field. `None` if it isn't a field, is a password, or can't be read.
    pub fn typed(&self) -> Option<String> {
        let u = self.0.get_focused_element().ok()?;
        if u.is_password().unwrap_or(true) || !matches!(u.get_control_type(), Ok(ControlType::Edit | ControlType::Document | ControlType::ComboBox)) {
            return None;
        }
        u.get_pattern::<UIValuePattern>().ok()?.get_value().ok()
    }
}

fn rect(r: &uiautomation::types::Rect) -> Rect {
    Rect { x: r.get_left(), y: r.get_top(), w: r.get_width(), h: r.get_height() }
}

/// Whether a box is ticked or a choice made. Without it, a model ticks a box and then unticks it.
fn ticked(u: &UIElement) -> Option<String> {
    let on = match u.get_cached_control_type().ok()? {
        ControlType::CheckBox => {
            let state: i32 = (&u.get_cached_property_value(UIProperty::ToggleToggleState).ok()?).try_into().ok()?;
            state == 1
        }
        ControlType::RadioButton => (&u.get_cached_property_value(UIProperty::SelectionItemIsSelected).ok()?).try_into().ok()?,
        _ => return None,
    };
    Some(if on { "on" } else { "off" }.into())
}

/// Where a slider stands, in apps that give it as a number only.
fn slid(u: &UIElement) -> Option<String> {
    if u.get_cached_control_type().ok()? != ControlType::Slider {
        return None;
    }
    let v: f64 = (&u.get_cached_property_value(UIProperty::RangeValueValue).ok()?).try_into().ok()?;
    Some(((v * 1000.0).round() / 1000.0).to_string())
}

fn describe(u: &UIElement) -> El {
    El {
        kind: u.get_control_type().map(|c| format!("{c:?}")).unwrap_or_default(),
        name: u.get_name().unwrap_or_default(),
        rect: u.get_bounding_rectangle().map(|r| rect(&r)).unwrap_or_default(),
        enabled: true,
        password: u.is_password().unwrap_or(false),
        ..Default::default()
    }
}

fn snapshot(uia: &UIAutomation, roots: &[isize], area: Rect, text: bool, found: &mut Found<UIElement>) -> uiautomation::Result<()> {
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
        // A picture with a label says something: the squares of a board often are one each.
        for k in [ControlType::Text, ControlType::Image] {
            kinds = uia.create_or_condition(kinds, of_kind(k)?)?;
        }
    }
    let shown = |off: bool| uia.create_property_condition(UIProperty::IsOffscreen, Variant::from(off), None);
    let cond = uia.create_and_condition(shown(false)?, kinds.clone())?;
    let read = |u: &UIElement, r: Rect| El {
        kind: u.get_cached_control_type().map(|c| if c == ControlType::Image { "Text".into() } else { format!("{c:?}") }).unwrap_or_default(),
        name: u.get_cached_name().unwrap_or_default(),
        value: ticked(u)
            .or_else(|| u.get_cached_property_value(UIProperty::ValueValue).and_then(|v| v.get_string()).ok().filter(|v| !v.is_empty()))
            .or_else(|| slid(u))
            .unwrap_or_default(),
        rect: r,
        focused: u.has_cached_keyboard_focus().unwrap_or(false),
        enabled: u.is_cached_enabled().unwrap_or(true),
        password: u.is_cached_password().unwrap_or(false),
        ..Default::default()
    };
    // The page in the window: its biggest document.
    let mut page: Option<(Rect, UIElement)> = None;
    let mut quick = true;

    for &root in roots {
        let Ok(root) = uia.element_from_handle(Handle::from(root)) else { continue };
        let t0 = Instant::now();
        let Ok(list) = root.find_all_build_cache(TreeScope::Descendants, &cond, &cache) else { continue };
        quick &= t0.elapsed() < SMALL_ENOUGH;
        for u in list {
            if found.full() {
                return Ok(());
            }
            let Ok(r) = u.get_cached_bounding_rectangle() else { continue };
            let Some(r) = rect(&r).intersect(&area) else { continue };
            if u.get_cached_control_type().is_ok_and(|k| k == ControlType::Document) && page.as_ref().is_none_or(|(p, _)| r.w * r.h > p.w * p.h) {
                page = Some((r, u.clone()));
            }
            found.add(read(&u, r), u);
        }
    }
    if let Some((view, page)) = page.filter(|_| quick && found.everything()) {
        let rest = uia.create_and_condition(shown(true)?, kinds)?;
        let list = page.find_all_build_cache(TreeScope::Descendants, &rest, &cache)?;
        let els = list.into_iter().filter_map(|u| Some((read(&u, rect(&u.get_cached_bounding_rectangle().ok()?)), u)));
        found.add_away(els.collect(), view);
    }
    Ok(())
}
