//! The controls on screen, read from the accessibility tree: buttons, fields,
//! links, menus. The model acts on them by number (`press #12`) instead of
//! guessing pixels, and the safety gate checks their *real* names.
//!
//! Numbers change on every look, so what is remembered (history, routines)
//! uses the name instead: `press [button "Search"]`.

use crate::instant::normalize;
use crate::redact::redact;
use serde::{Deserialize, Serialize};

/// Most elements ever listed to the model.
pub const MAX_LISTED: usize = 120;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Element {
    /// Number in this snapshot, from 1.
    pub id: u32,
    /// `button`, `textfield`, `link`, `checkbox`, `menuitem`, `tab`…
    pub role: String,
    pub name: String,
    /// Text of a field, state of a checkbox. Never set for password fields.
    pub value: Option<String>,
    /// x, y, width, height in screen units (what the pointer uses).
    pub rect: (i32, i32, i32, i32),
    pub enabled: bool,
    pub focused: bool,
    /// Password field: its value is never read.
    pub secure: bool,
    pub editable: bool,
}

impl Element {
    pub fn center(&self) -> (i32, i32) {
        (self.rect.0 + self.rect.2 / 2, self.rect.1 + self.rect.3 / 2)
    }

    pub fn contains(&self, x: i32, y: i32) -> bool {
        let (l, t, w, h) = self.rect;
        x >= l && y >= t && x < l + w && y < t + h
    }

    fn area(&self) -> i64 {
        self.rect.2 as i64 * self.rect.3 as i64
    }

    /// `button "Search"`
    pub fn describe(&self) -> String {
        format!("{} {}", self.role, crate::grammar::quote(&clip(&self.name, 80)))
    }

    pub fn by_name(&self) -> ElementRef {
        ElementRef::Named { role: self.role.clone(), name: self.name.clone() }
    }
}

fn clip(s: &str, n: usize) -> String {
    let one_line = s.split_whitespace().collect::<Vec<_>>().join(" ");
    if one_line.chars().count() <= n {
        one_line
    } else {
        one_line.chars().take(n - 1).chain(['…']).collect()
    }
}

/// How a command names the element it acts on.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum ElementRef {
    /// `#12`: only valid in the snapshot the model was shown.
    Id(u32),
    /// `[button "Search"]`: survives moves, resizes and restarts.
    Named { role: String, name: String },
}

impl ElementRef {
    pub fn to_text(&self) -> String {
        match self {
            ElementRef::Id(n) => format!("#{n}"),
            ElementRef::Named { role, name } => format!("[{role} {}]", crate::grammar::quote(name)),
        }
    }
}

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum FindError {
    #[error("{0} is not on screen / {0} no está en pantalla")]
    Missing(String),
    #[error("{1} elements match {0}: use its number or its coordinates / hay {1} elementos {0}")]
    Ambiguous(String, usize),
}

/// Resolve a reference against a snapshot.
pub fn find<'a>(elements: &'a [Element], r: &ElementRef) -> Result<&'a Element, FindError> {
    match r {
        ElementRef::Id(n) => elements.iter().find(|e| e.id == *n).ok_or_else(|| FindError::Missing(r.to_text())),
        ElementRef::Named { role, name } => {
            let want = normalize(name);
            let hits: Vec<&Element> =
                elements.iter().filter(|e| (role.is_empty() || e.role == *role) && normalize(&e.name) == want).collect();
            match hits.len() {
                0 => Err(FindError::Missing(r.to_text())),
                1 => Ok(hits[0]),
                n => Err(FindError::Ambiguous(r.to_text(), n)),
            }
        }
    }
}

/// The smallest element under a screen point.
pub fn at(elements: &[Element], x: i32, y: i32) -> Option<&Element> {
    elements.iter().filter(|e| e.contains(x, y)).min_by_key(|e| e.area())
}

/// Every element under a screen point, for the safety gate: a button inside a
/// link, an icon inside a button.
pub fn all_at(elements: &[Element], x: i32, y: i32) -> Vec<&Element> {
    elements.iter().filter(|e| e.contains(x, y)).collect()
}

/// The list the model reads. `to_frame` maps screen units to screenshot pixels.
pub fn listing(elements: &[Element], to_frame: impl Fn(i32, i32) -> (i32, i32)) -> String {
    let mut out = String::new();
    for e in elements.iter().take(MAX_LISTED) {
        let (cx, cy) = e.center();
        let (x, y) = to_frame(cx, cy);
        out.push_str(&format!("#{} {} @{x},{y}", e.id, e.describe()));
        if e.secure {
            out.push_str(" password");
        } else if let Some(v) = e.value.as_deref().filter(|v| !v.trim().is_empty()) {
            out.push_str(&format!(" = {}", crate::grammar::quote(&redact(&clip(v, 60), &[]))));
        }
        if e.focused {
            out.push_str(" focused");
        }
        if !e.enabled {
            out.push_str(" disabled");
        }
        out.push('\n');
    }
    if elements.len() > MAX_LISTED {
        out.push_str(&format!("({} more not listed)\n", elements.len() - MAX_LISTED));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn el(id: u32, role: &str, name: &str, rect: (i32, i32, i32, i32)) -> Element {
        Element { id, role: role.into(), name: name.into(), rect, enabled: true, ..Default::default() }
    }

    #[test]
    fn finding() {
        let es =
            [el(1, "button", "Búsqueda", (0, 0, 10, 10)), el(2, "button", "Ok", (20, 0, 10, 10)), el(3, "button", "OK", (40, 0, 10, 10))];
        assert_eq!(find(&es, &ElementRef::Id(2)).unwrap().id, 2);
        assert_eq!(find(&es, &ElementRef::Named { role: "button".into(), name: "busqueda".into() }).unwrap().id, 1);
        assert!(matches!(find(&es, &ElementRef::Named { role: "button".into(), name: "ok".into() }), Err(FindError::Ambiguous(_, 2))));
        assert!(matches!(find(&es, &ElementRef::Id(9)), Err(FindError::Missing(_))));
    }

    #[test]
    fn smallest_wins_and_passwords_stay_out() {
        let mut pw = el(2, "textfield", "Password", (10, 10, 20, 10));
        pw.secure = true;
        pw.value = Some("hunter2".into());
        let es = [el(1, "group", "Form", (0, 0, 100, 100)), pw];
        assert_eq!(at(&es, 15, 15).unwrap().id, 2);
        assert_eq!(all_at(&es, 15, 15).len(), 2);
        let l = listing(&es, |x, y| (x, y));
        assert!(l.contains("#2 textfield \"Password\" @20,15 password"));
        assert!(!l.contains("hunter2"));
    }
}
