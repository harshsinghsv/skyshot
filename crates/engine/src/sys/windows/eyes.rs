//! Windows UI Automation. Every property arrives in one cached cross-process query
//! instead of a call per property.

use uiautomation::patterns::{UIPatternType, UIValuePattern};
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
];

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
        kinds = uia.create_or_condition(kinds, of_kind(ControlType::Text)?)?;
    }
    let visible = uia.create_property_condition(UIProperty::IsOffscreen, Variant::from(false), None)?;
    let cond = uia.create_and_condition(visible, kinds)?;

    for &root in roots {
        let Ok(root) = uia.element_from_handle(Handle::from(root)) else { continue };
        let Ok(list) = root.find_all_build_cache(TreeScope::Descendants, &cond, &cache) else { continue };
        for u in list {
            if found.full() {
                return Ok(());
            }
            let Ok(r) = u.get_cached_bounding_rectangle() else { continue };
            let Some(r) = rect(&r).intersect(&area) else { continue };
            let el = El {
                id: 0,
                kind: u.get_cached_control_type().map(|c| format!("{c:?}")).unwrap_or_default(),
                name: u.get_cached_name().unwrap_or_default(),
                value: u.get_cached_property_value(UIProperty::ValueValue).and_then(|v| v.get_string()).unwrap_or_default(),
                rect: r,
                focused: u.has_cached_keyboard_focus().unwrap_or(false),
                enabled: u.is_cached_enabled().unwrap_or(true),
                password: u.is_cached_password().unwrap_or(false),
            };
            found.add(el, u);
        }
    }
    Ok(())
}
