//! The macOS Accessibility API (the same permission that lets AstroPilot
//! post input).

use super::{number, same, LOOK_BUDGET, MAX_NODES};
use accessibility_sys::*;
use astropilot_core::brain::ElementAction;
use astropilot_core::Element;
use core_foundation::array::CFArray;
use core_foundation::base::{CFType, TCFType};
use core_foundation::boolean::CFBoolean;
use core_foundation::string::CFString;
use std::collections::VecDeque;
use std::ffi::c_void;
use std::time::Instant;

pub struct Backend {
    handles: Vec<CFType>,
}

/// CoreGraphics geometry, as the AX API hands it over.
#[repr(C)]
#[derive(Default, Clone, Copy)]
struct Pair {
    a: f64,
    b: f64,
}

fn role(name: &str) -> Option<&'static str> {
    Some(match name {
        "AXButton" | "AXMenuButton" | "AXDisclosureTriangle" => "button",
        "AXCheckBox" => "checkbox",
        "AXSwitch" => "switch",
        "AXRadioButton" => "radio",
        "AXTextField" | "AXTextArea" | "AXSearchField" => "textfield",
        "AXLink" => "link",
        "AXPopUpButton" | "AXComboBox" => "combobox",
        "AXMenuItem" | "AXMenuBarItem" => "menuitem",
        "AXTab" => "tab",
        "AXCell" | "AXRow" => "item",
        "AXSlider" => "slider",
        "AXIncrementor" => "spinner",
        _ => return None,
    })
}

fn element(e: &CFType) -> AXUIElementRef {
    e.as_CFTypeRef() as AXUIElementRef
}

fn get(e: &CFType, attribute: &str) -> Option<CFType> {
    let mut out: *const c_void = std::ptr::null();
    let name = CFString::new(attribute);
    let err = unsafe { AXUIElementCopyAttributeValue(element(e), name.as_concrete_TypeRef(), &mut out) };
    // The Copy rule: we own what comes back.
    (err == kAXErrorSuccess && !out.is_null()).then(|| unsafe { CFType::wrap_under_create_rule(out) })
}

fn text(e: &CFType, attribute: &str) -> Option<String> {
    get(e, attribute)?.downcast::<CFString>().map(|s| s.to_string()).filter(|s| !s.trim().is_empty())
}

fn flag(e: &CFType, attribute: &str) -> Option<bool> {
    get(e, attribute)?.downcast::<CFBoolean>().map(bool::from)
}

fn pair(e: &CFType, attribute: &str, kind: AXValueType) -> Option<Pair> {
    let v = get(e, attribute)?;
    let mut p = Pair::default();
    unsafe { AXValueGetValue(v.as_CFTypeRef() as AXValueRef, kind, &mut p as *mut Pair as *mut c_void) }.then_some(p)
}

fn children(e: &CFType) -> Vec<CFType> {
    let Some(v) = get(e, kAXChildrenAttribute) else { return Vec::new() };
    if !v.instance_of::<CFArray>() {
        return Vec::new();
    }
    let array: CFArray<CFType> = unsafe { CFArray::wrap_under_get_rule(v.as_CFTypeRef() as _) };
    array.iter().take(300).map(|c| (*c).clone()).collect()
}

fn name(e: &CFType) -> String {
    text(e, "AXTitle")
        .or_else(|| text(e, "AXDescription"))
        .or_else(|| text(e, "AXPlaceholderValue"))
        .or_else(|| text(e, "AXHelp"))
        .unwrap_or_default()
        .trim()
        .to_string()
}

fn kind_of(e: &CFType) -> Option<&'static str> {
    text(e, "AXRole").as_deref().and_then(role)
}

fn describe(e: &CFType) -> Option<Element> {
    let kind = kind_of(e)?;
    let at = pair(e, "AXPosition", kAXValueTypeCGPoint)?;
    let size = pair(e, "AXSize", kAXValueTypeCGSize)?;
    let secure = text(e, "AXSubrole").as_deref() == Some("AXSecureTextField");
    let editable = kind == "textfield";
    Some(Element {
        id: 0,
        role: kind.into(),
        name: name(e),
        value: if editable && !secure { text(e, "AXValue").map(|v| v.chars().take(200).collect()) } else { None },
        rect: (at.a as i32, at.b as i32, size.a as i32, size.b as i32),
        enabled: flag(e, "AXEnabled").unwrap_or(true),
        focused: flag(e, "AXFocused").unwrap_or(false),
        secure,
        editable,
    })
}

impl Backend {
    pub fn new() -> anyhow::Result<Self> {
        anyhow::ensure!(unsafe { AXIsProcessTrusted() }, "Accessibility is not allowed yet / falta permitir Accesibilidad");
        Ok(Self { handles: Vec::new() })
    }

    fn look(&self) -> Vec<(Element, CFType)> {
        let Ok(front) = active_win_pos_rs::get_active_window() else { return Vec::new() };
        let app = unsafe { CFType::wrap_under_create_rule(AXUIElementCreateApplication(front.process_id as i32) as _) };
        unsafe {
            AXUIElementSetMessagingTimeout(element(&app), 0.5);
            // Electron and Chromium apps build their tree only when asked.
            let name = CFString::new("AXManualAccessibility");
            AXUIElementSetAttributeValue(element(&app), name.as_concrete_TypeRef(), CFBoolean::true_value().as_CFTypeRef());
        }
        let Some(window) = get(&app, kAXFocusedWindowAttribute) else { return Vec::new() };
        let frame = pair(&window, "AXPosition", kAXValueTypeCGPoint).zip(pair(&window, "AXSize", kAXValueTypeCGSize));
        let started = Instant::now();
        let mut found = Vec::new();
        let mut queue = VecDeque::from([window]);
        let mut seen = 0;
        while let Some(e) = queue.pop_front() {
            seen += 1;
            if seen > MAX_NODES || started.elapsed() > LOOK_BUDGET {
                break;
            }
            queue.extend(children(&e));
            if let Some(el) = describe(&e) {
                // Rows scrolled out of the window are in the tree too.
                let (cx, cy) = el.center();
                let visible = frame.map(|(p, s)| {
                    let (x, y) = (cx as f64, cy as f64);
                    x >= p.a && y >= p.b && x < p.a + s.a && y < p.b + s.b
                });
                if visible.unwrap_or(true) {
                    found.push((el, e));
                }
            }
        }
        found.sort_by_key(|(e, _)| (e.rect.1 / 12, e.rect.0));
        found
    }

    pub fn snapshot(&mut self) -> Vec<Element> {
        let (elements, handles) = number(self.look());
        self.handles = handles;
        elements
    }

    pub fn act(&mut self, el: &Element, action: &ElementAction) -> anyhow::Result<bool> {
        let gone = || anyhow::anyhow!("the control is gone / el control ya no está");
        let e = self.handles.get(el.id.wrapping_sub(1) as usize).ok_or_else(gone)?;
        same(el, kind_of(e).ok_or_else(gone)?, &name(e))?;
        let set = |attribute: &str, value: &CFType| {
            let a = CFString::new(attribute);
            unsafe { AXUIElementSetAttributeValue(element(e), a.as_concrete_TypeRef(), value.as_CFTypeRef()) == kAXErrorSuccess }
        };
        Ok(match action {
            ElementAction::Focus => set("AXFocused", &CFBoolean::true_value().as_CFType()),
            ElementAction::SetText(t) => {
                set("AXFocused", &CFBoolean::true_value().as_CFType());
                set("AXValue", &CFString::new(t).as_CFType())
            }
            ElementAction::Press => {
                let press = CFString::new("AXPress");
                unsafe { AXUIElementPerformAction(element(e), press.as_concrete_TypeRef()) == kAXErrorSuccess }
            }
        })
    }
}
