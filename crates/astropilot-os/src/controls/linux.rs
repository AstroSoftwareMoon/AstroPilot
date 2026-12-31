//! AT-SPI over D-Bus (GTK, Qt, Firefox, LibreOffice, Electron…).

use super::{number, same, LOOK_BUDGET, MAX_NODES};
use astropilot_core::brain::ElementAction;
use astropilot_core::Element;
use futures::future::join_all;
use std::time::Instant;
use zbus::zvariant::{DynamicType, OwnedObjectPath};
use zbus::Connection;

const ROOT: &str = "/org/a11y/atspi/accessible/root";
const ACCESSIBLE: &str = "org.a11y.atspi.Accessible";
const APPLICATION: &str = "org.a11y.atspi.Application";
const COMPONENT: &str = "org.a11y.atspi.Component";
const ACTION: &str = "org.a11y.atspi.Action";
const EDITABLE: &str = "org.a11y.atspi.EditableText";
const TEXT: &str = "org.a11y.atspi.Text";

// AtspiStateType bits.
const ACTIVE: u64 = 1 << 1;
const EDITABLE_STATE: u64 = 1 << 7;
const ENABLED: u64 = 1 << 8;
const FOCUSED: u64 = 1 << 12;
const SENSITIVE: u64 = 1 << 24;
const SHOWING: u64 = 1 << 25;

type Node = (String, OwnedObjectPath);

pub struct Backend {
    rt: tokio::runtime::Runtime,
    bus: Connection,
    handles: Vec<Node>,
}

/// Actionable roles, with one name for each kind on every platform.
fn role(name: &str) -> Option<&'static str> {
    Some(match name {
        "push button" | "button" | "push button menu" => "button",
        "toggle button" | "switch" => "switch",
        "check box" => "checkbox",
        "radio button" => "radio",
        "entry" | "text" | "password text" | "search box" | "date editor" => "textfield",
        "link" => "link",
        "combo box" => "combobox",
        "menu item" | "check menu item" | "radio menu item" => "menuitem",
        "menu" => "menu",
        "page tab" => "tab",
        "list item" => "listitem",
        "tree item" | "table cell" | "table row" | "icon" => "item",
        "slider" => "slider",
        "spin button" => "spinner",
        _ => return None,
    })
}

async fn call<B, R>(bus: &Connection, n: &Node, iface: &str, method: &str, body: &B) -> zbus::Result<R>
where
    B: serde::Serialize + DynamicType,
    R: serde::de::DeserializeOwned + zbus::zvariant::Type,
{
    let m = bus.call_method(Some(n.0.as_str()), n.1.as_str(), Some(iface), method, body).await?;
    m.body().deserialize::<R>()
}

async fn property(bus: &Connection, n: &Node, iface: &str, name: &str) -> String {
    let v: zbus::Result<zbus::zvariant::OwnedValue> = call(bus, n, "org.freedesktop.DBus.Properties", "Get", &(iface, name)).await;
    v.ok().and_then(|v| String::try_from(v).ok()).unwrap_or_default().trim().to_string()
}

async fn name_of(bus: &Connection, n: &Node) -> String {
    property(bus, n, ACCESSIBLE, "Name").await
}

async fn state_of(bus: &Connection, n: &Node) -> u64 {
    let s: Vec<u32> = call(bus, n, ACCESSIBLE, "GetState", &()).await.unwrap_or_default();
    s.first().copied().unwrap_or(0) as u64 | (s.get(1).copied().unwrap_or(0) as u64) << 32
}

async fn children_of(bus: &Connection, n: &Node) -> Vec<Node> {
    let mut c: Vec<Node> = call(bus, n, ACCESSIBLE, "GetChildren", &()).await.unwrap_or_default();
    c.truncate(300);
    c
}

/// One node: what it is (when actionable) and what is inside it.
async fn visit(bus: &Connection, n: Node) -> (Option<(Element, Node)>, Vec<Node>) {
    let (state, children, role_name) =
        tokio::join!(state_of(bus, &n), children_of(bus, &n), call::<_, String>(bus, &n, ACCESSIBLE, "GetRoleName", &()));
    if state & SHOWING == 0 {
        return (None, Vec::new());
    }
    let role_name = role_name.unwrap_or_default();
    let Some(kind) = role(&role_name) else { return (None, children) };
    let secure = role_name == "password text";
    let editable = kind == "textfield" && (secure || state & EDITABLE_STATE != 0);
    if kind == "textfield" && !editable {
        return (None, children); // plain text on screen
    }
    let (name, rect) = tokio::join!(name_of(bus, &n), call::<_, (i32, i32, i32, i32)>(bus, &n, COMPONENT, "GetExtents", &0u32));
    let value = if editable && !secure { call::<_, String>(bus, &n, TEXT, "GetText", &(0i32, 200i32)).await.ok() } else { None };
    let el = Element {
        id: 0,
        role: kind.into(),
        name,
        value,
        rect: rect.unwrap_or_default(),
        enabled: state & (ENABLED | SENSITIVE) != 0,
        focused: state & FOCUSED != 0,
        secure,
        editable,
    };
    (Some((el, n)), children)
}

/// Windows that have the focus. A dialog comes after the window it covers.
async fn active_window(bus: &Connection) -> Option<Node> {
    let root: Node = ("org.a11y.atspi.Registry".into(), OwnedObjectPath::try_from(ROOT).ok()?);
    let apps = children_of(bus, &root).await;
    let windows: Vec<Node> = join_all(apps.iter().map(|a| children_of(bus, a))).await.into_iter().flatten().collect();
    let states = join_all(windows.iter().map(|w| state_of(bus, w))).await;
    windows.into_iter().zip(states).filter(|(_, s)| s & ACTIVE != 0).map(|(w, _)| w).next_back()
}

/// Toolkits report positions in their own units: GTK 3 divides by its scale
/// on HiDPI screens and GTK 4 counts from the window's corner. Compare the
/// window with what X11 says about it, and convert to physical pixels.
struct Units {
    scale: f64,
    dx: i32,
    dy: i32,
}

impl Units {
    async fn of(bus: &Connection, window: &Node) -> Self {
        let told: Option<(i32, i32, i32, i32)> = call(bus, window, COMPONENT, "GetExtents", &0u32).await.ok();
        // Asked, not guessed: a window in the corner of the screen also says (0, 0).
        let app: Option<Node> = call(bus, window, ACCESSIBLE, "GetApplication", &()).await.ok();
        let gtk4 = match app {
            Some(app) => {
                property(bus, &app, APPLICATION, "ToolkitName").await.eq_ignore_ascii_case("gtk")
                    && property(bus, &app, APPLICATION, "Version").await.starts_with('4')
            }
            None => false,
        };
        Self::compare(told, crate::focus::front_geometry(), gtk4)
    }

    fn compare(told: Option<(i32, i32, i32, i32)>, real: Option<(i32, i32, i32)>, inside_window: bool) -> Self {
        let mut u = Units { scale: 1.0, dx: 0, dy: 0 };
        let (Some((_, _, w, _)), Some((rx, ry, rw))) = (told, real) else { return u };
        if w > 0 && rw > 0 {
            // Scales come in quarters; borders and shadows are a few pixels.
            u.scale = ((rw as f64 / w as f64) * 4.0).round().max(4.0) / 4.0;
        }
        if inside_window {
            (u.dx, u.dy) = (rx, ry);
        }
        u
    }

    fn real(&self, r: (i32, i32, i32, i32)) -> (i32, i32, i32, i32) {
        let k = |v: i32| (v as f64 * self.scale).round() as i32;
        (k(r.0) + self.dx, k(r.1) + self.dy, k(r.2), k(r.3))
    }
}

async fn look(bus: &Connection) -> Vec<(Element, Node)> {
    let started = Instant::now();
    let Some(window) = active_window(bus).await else { return Vec::new() };
    let units = Units::of(bus, &window).await;
    let mut found = Vec::new();
    let mut level = vec![window];
    let mut seen = 0;
    while !level.is_empty() && seen < MAX_NODES && started.elapsed() < LOOK_BUDGET {
        level.truncate(MAX_NODES - seen);
        seen += level.len();
        let mut next = Vec::new();
        for chunk in level.chunks(64) {
            for (el, children) in join_all(chunk.iter().map(|n| visit(bus, n.clone()))).await {
                found.extend(el);
                next.extend(children);
            }
            if started.elapsed() >= LOOK_BUDGET {
                break;
            }
        }
        level = next;
    }
    for (e, _) in &mut found {
        e.rect = units.real(e.rect);
    }
    // Reading order.
    found.sort_by_key(|(e, _)| (e.rect.1 / 12, e.rect.0));
    found
}

impl Backend {
    pub fn new() -> anyhow::Result<Self> {
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build()?;
        let bus = rt.block_on(async {
            let session = Connection::session().await?;
            // Ask toolkits to expose their controls.
            let on = zbus::zvariant::Value::from(true);
            let _ = session
                .call_method(
                    Some("org.a11y.Bus"),
                    "/org/a11y/bus",
                    Some("org.freedesktop.DBus.Properties"),
                    "Set",
                    &("org.a11y.Status", "IsEnabled", on),
                )
                .await;
            let m = session.call_method(Some("org.a11y.Bus"), "/org/a11y/bus", Some("org.a11y.Bus"), "GetAddress", &()).await?;
            let address: String = m.body().deserialize()?;
            zbus::connection::Builder::address(address.as_str())?.build().await
        })?;
        Ok(Self { rt, bus, handles: Vec::new() })
    }

    pub fn snapshot(&mut self) -> Vec<Element> {
        let (elements, handles) = number(self.rt.block_on(look(&self.bus)));
        self.handles = handles;
        elements
    }

    pub fn act(&mut self, el: &Element, action: &ElementAction) -> anyhow::Result<bool> {
        let node = self
            .handles
            .get(el.id.wrapping_sub(1) as usize)
            .cloned()
            .ok_or_else(|| anyhow::anyhow!("the control is gone / el control ya no está"))?;
        let bus = &self.bus;
        self.rt.block_on(async move {
            let now = call::<_, String>(bus, &node, ACCESSIBLE, "GetRoleName", &())
                .await
                .map_err(|_| anyhow::anyhow!("the control is gone / el control ya no está"))?;
            same(el, role(&now).unwrap_or_default(), &name_of(bus, &node).await)?;
            match action {
                ElementAction::SetText(t) => Ok(call(bus, &node, EDITABLE, "SetTextContents", t).await.unwrap_or(false)),
                ElementAction::Focus => Ok(call(bus, &node, COMPONENT, "GrabFocus", &()).await.unwrap_or(false)),
                ElementAction::Press => {
                    let actions: Vec<(String, String, String)> = call(bus, &node, ACTION, "GetActions", &()).await.unwrap_or_default();
                    let wanted = ["click", "press", "activate", "jump", "toggle", "open"];
                    let index = actions.iter().position(|(n, _, _)| wanted.contains(&n.to_lowercase().as_str()));
                    match index {
                        Some(i) => Ok(call(bus, &node, ACTION, "DoAction", &(i as i32)).await.unwrap_or(false)),
                        None => Ok(false),
                    }
                }
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn units() {
        let r = (10, 20, 30, 40);
        // Same units, with a frame a few pixels wider.
        assert_eq!(Units::compare(Some((99, 80, 562, 300)), Some((100, 100, 560)), false).real(r), r);
        // The same window in the corner of the screen.
        assert_eq!(Units::compare(Some((0, 0, 562, 300)), Some((1, 20, 560)), false).real(r), r);
        // GTK 3 at 200 %.
        assert_eq!(Units::compare(Some((50, 50, 560, 300)), Some((100, 100, 1120)), false).real(r), (20, 40, 60, 80));
        // GTK 4: positions inside the window.
        assert_eq!(Units::compare(Some((0, 0, 560, 300)), Some((100, 200, 560)), true).real(r), (110, 220, 30, 40));
        assert_eq!(Units::compare(None, None, true).real(r), r);
    }
}
