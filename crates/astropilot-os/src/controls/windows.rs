//! UI Automation. Everything a look needs comes in one cached request, so
//! large windows stay fast.

use super::{number, same, MAX_NODES};
use astropilot_core::brain::ElementAction;
use astropilot_core::Element;
use uiautomation::patterns::{UIExpandCollapsePattern, UIInvokePattern, UISelectionItemPattern, UITogglePattern, UIValuePattern};
use uiautomation::types::{ControlType, Handle, TreeScope, UIProperty};
use uiautomation::{UIAutomation, UIElement};

#[link(name = "user32")]
extern "system" {
    fn GetForegroundWindow() -> isize;
}

pub struct Backend {
    ui: UIAutomation,
    handles: Vec<UIElement>,
}

fn role(t: ControlType) -> Option<&'static str> {
    Some(match t {
        ControlType::Button | ControlType::SplitButton => "button",
        ControlType::CheckBox => "checkbox",
        ControlType::RadioButton => "radio",
        ControlType::Edit | ControlType::Document => "textfield",
        ControlType::Hyperlink => "link",
        ControlType::ComboBox => "combobox",
        ControlType::MenuItem => "menuitem",
        ControlType::TabItem => "tab",
        ControlType::ListItem => "listitem",
        ControlType::TreeItem | ControlType::DataItem => "item",
        ControlType::Slider => "slider",
        ControlType::Spinner => "spinner",
        _ => return None,
    })
}

impl Backend {
    pub fn new() -> anyhow::Result<Self> {
        Ok(Self { ui: UIAutomation::new()?, handles: Vec::new() })
    }

    fn look(&self) -> uiautomation::Result<Vec<(Element, UIElement)>> {
        let hwnd = unsafe { GetForegroundWindow() };
        if hwnd == 0 {
            return Ok(Vec::new());
        }
        let window = self.ui.element_from_handle(Handle::from(hwnd))?;
        let cache = self.ui.create_cache_request()?;
        for p in [
            UIProperty::Name,
            UIProperty::ControlType,
            UIProperty::BoundingRectangle,
            UIProperty::IsEnabled,
            UIProperty::IsOffscreen,
            UIProperty::IsPassword,
            UIProperty::HasKeyboardFocus,
        ] {
            cache.add_property(p)?;
        }
        let all = window.find_all_build_cache(TreeScope::Descendants, &self.ui.get_control_view_condition()?, &cache)?;
        let mut found = Vec::new();
        for e in all.into_iter().take(MAX_NODES) {
            let Some(kind) = e.get_cached_control_type().ok().and_then(role) else { continue };
            if e.is_cached_offscreen().unwrap_or(false) {
                continue;
            }
            let secure = e.is_cached_password().unwrap_or(false);
            let r = e.get_cached_bounding_rectangle()?;
            let (mut value, mut editable) = (None, false);
            if kind == "textfield" || kind == "combobox" {
                if let Ok(p) = e.get_pattern::<UIValuePattern>() {
                    editable = kind == "textfield" && !p.is_readonly().unwrap_or(true);
                    if !secure {
                        value = p.get_value().ok().map(|v| v.chars().take(200).collect());
                    }
                }
            }
            let el = Element {
                id: 0,
                role: kind.into(),
                name: e.get_cached_name().unwrap_or_default().trim().to_string(),
                value,
                rect: (r.get_left(), r.get_top(), r.get_right() - r.get_left(), r.get_bottom() - r.get_top()),
                enabled: e.is_cached_enabled().unwrap_or(true),
                focused: e.has_cached_keyboard_focus().unwrap_or(false),
                secure,
                editable,
            };
            found.push((el, e));
        }
        Ok(found)
    }

    pub fn snapshot(&mut self) -> Vec<Element> {
        let (elements, handles) = number(self.look().unwrap_or_default());
        self.handles = handles;
        elements
    }

    pub fn act(&mut self, el: &Element, action: &ElementAction) -> anyhow::Result<bool> {
        let gone = || anyhow::anyhow!("the control is gone / el control ya no está");
        let e = self.handles.get(el.id.wrapping_sub(1) as usize).ok_or_else(gone)?;
        let kind = e.get_control_type().map_err(|_| gone())?;
        same(el, role(kind).unwrap_or_default(), e.get_name().unwrap_or_default().trim())?;
        Ok(match action {
            ElementAction::Focus => e.set_focus().is_ok(),
            ElementAction::SetText(t) => {
                e.get_pattern::<UIValuePattern>().map(|p| !p.is_readonly().unwrap_or(true) && p.set_value(t).is_ok()).unwrap_or(false)
            }
            ElementAction::Press => {
                if let Ok(p) = e.get_pattern::<UIInvokePattern>() {
                    p.invoke().is_ok()
                } else if let Ok(p) = e.get_pattern::<UITogglePattern>() {
                    p.toggle().is_ok()
                } else if let Ok(p) = e.get_pattern::<UISelectionItemPattern>() {
                    p.select().is_ok()
                } else if let Ok(p) = e.get_pattern::<UIExpandCollapsePattern>() {
                    p.expand().is_ok()
                } else {
                    false
                }
            }
        })
    }
}
