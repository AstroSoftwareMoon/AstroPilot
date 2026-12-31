//! Remember the window you were working in and give it the focus back after
//! AstroPilot had to ask something. Without this, the next keystrokes would
//! go to AstroPilot's own window.

use astropilot_core::brain::Covering;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Window(u64);

impl Window {
    /// The window in front now.
    pub fn in_front() -> Option<Self> {
        platform::front().filter(|w| *w != 0).map(Window)
    }

    /// Bring it back to the front. Best effort: it may be gone.
    pub fn focus(self) {
        platform::focus(self.0);
    }
}

/// What is on top of a screen point: the app in front, or something else?
pub fn covering(x: i32, y: i32) -> Covering {
    platform::covering(x, y)
}

/// Can windows be transparent here? Without a compositor (some light Linux
/// desktops) a transparent window is a black rectangle over everything.
pub fn can_be_transparent() -> bool {
    #[cfg(all(unix, not(target_os = "macos")))]
    return std::env::var_os("WAYLAND_DISPLAY").is_some() || platform::has_compositor();
    #[cfg(any(windows, target_os = "macos"))]
    true
}

#[cfg(target_os = "windows")]
mod platform {
    use super::Covering;
    #[link(name = "user32")]
    extern "system" {
        fn GetForegroundWindow() -> isize;
        fn SetForegroundWindow(hwnd: isize) -> i32;
        fn WindowFromPoint(point: Point) -> isize;
        fn GetWindowThreadProcessId(hwnd: isize, pid: *mut u32) -> u32;
    }
    #[repr(C)]
    struct Point {
        x: i32,
        y: i32,
    }
    /// By process: menus and drop-downs are windows of their own. Windows
    /// that let clicks through (the companion) are skipped by the system.
    pub fn covering(x: i32, y: i32) -> Covering {
        let pid = |w: isize| {
            let mut p = 0;
            unsafe { GetWindowThreadProcessId(w, &mut p) };
            p
        };
        let (top, front) = unsafe { (WindowFromPoint(Point { x, y }), GetForegroundWindow()) };
        match pid(top) {
            p if top == 0 || p == pid(front) => Covering::Nothing,
            p if p == std::process::id() => Covering::Own,
            _ => Covering::Other,
        }
    }
    pub fn front() -> Option<u64> {
        Some(unsafe { GetForegroundWindow() } as u64)
    }
    pub fn focus(w: u64) {
        unsafe { SetForegroundWindow(w as isize) };
    }
}

/// On macOS the unit is the application: its process id.
#[cfg(target_os = "macos")]
mod platform {
    use super::Covering;
    use accessibility_sys::*;
    use core_foundation::base::{CFType, TCFType};
    use core_foundation::boolean::CFBoolean;
    use core_foundation::string::CFString;

    /// `Own` is never reported: the companion may answer for every point.
    pub fn covering(x: i32, y: i32) -> Covering {
        let Some(front) = front() else { return Covering::Nothing };
        unsafe {
            let all = CFType::wrap_under_create_rule(AXUIElementCreateSystemWide() as _);
            let mut hit: AXUIElementRef = std::ptr::null_mut();
            if AXUIElementCopyElementAtPosition(all.as_CFTypeRef() as AXUIElementRef, x as f32, y as f32, &mut hit) != kAXErrorSuccess
                || hit.is_null()
            {
                return Covering::Nothing;
            }
            let hit = CFType::wrap_under_create_rule(hit as _);
            let mut pid = 0;
            if AXUIElementGetPid(hit.as_CFTypeRef() as AXUIElementRef, &mut pid) != kAXErrorSuccess || pid as u64 == front {
                Covering::Nothing
            } else {
                Covering::Other
            }
        }
    }
    pub fn front() -> Option<u64> {
        active_win_pos_rs::get_active_window().ok().map(|w| w.process_id)
    }
    pub fn focus(pid: u64) {
        unsafe {
            let app = CFType::wrap_under_create_rule(AXUIElementCreateApplication(pid as i32) as _);
            let name = CFString::new("AXFrontmost");
            AXUIElementSetAttributeValue(
                app.as_CFTypeRef() as AXUIElementRef,
                name.as_concrete_TypeRef(),
                CFBoolean::true_value().as_CFTypeRef(),
            );
        }
    }
}

#[cfg(all(unix, not(target_os = "macos")))]
mod platform {
    use super::Covering;
    use x11rb::connection::Connection;
    use x11rb::protocol::xproto::{AtomEnum, ClientMessageEvent, ConnectionExt, EventMask, MapState};

    pub fn front() -> Option<u64> {
        let (c, screen) = x11rb::connect(None).ok()?;
        let root = c.setup().roots.get(screen)?.root;
        let atom = c.intern_atom(false, b"_NET_ACTIVE_WINDOW").ok()?.reply().ok()?.atom;
        let r = c.get_property(false, root, atom, AtomEnum::WINDOW, 0, 1).ok()?.reply().ok()?;
        let w = r.value32()?.next()?;
        Some(w as u64)
    }
    /// Walk the windows from the top until one contains the point.
    pub fn covering(x: i32, y: i32) -> Covering {
        let look = || -> Option<Covering> {
            let front = front()? as u32;
            let (c, screen) = x11rb::connect(None).ok()?;
            let root = c.setup().roots.get(screen)?.root;
            let atom = |n: &[u8]| Some(c.intern_atom(false, n).ok()?.reply().ok()?.atom);
            let stacking =
                c.get_property(false, root, atom(b"_NET_CLIENT_LIST_STACKING")?, AtomEnum::WINDOW, 0, 1024).ok()?.reply().ok()?;
            let (name, utf8) = (atom(b"_NET_WM_NAME")?, atom(b"UTF8_STRING")?);
            let windows: Vec<u32> = stacking.value32()?.collect();
            for w in windows.into_iter().rev() {
                if w == front {
                    return Some(Covering::Nothing);
                }
                let title = c.get_property(false, w, name, utf8, 0, 64).ok()?.reply().ok().map(|r| r.value).unwrap_or_default();
                if title == b"AstroPilot overlay" {
                    continue; // lets clicks through
                }
                let visible = c.get_window_attributes(w).ok()?.reply().ok().is_some_and(|a| a.map_state == MapState::VIEWABLE);
                let (Some(g), Some(at)) = (c.get_geometry(w).ok()?.reply().ok(), c.translate_coordinates(w, root, 0, 0).ok()?.reply().ok())
                else {
                    continue;
                };
                let (dx, dy) = (x - at.dst_x as i32, y - at.dst_y as i32);
                if visible && dx >= 0 && dy >= 0 && dx < g.width as i32 && dy < g.height as i32 {
                    return Some(if title == b"AstroPilot pill" { Covering::Own } else { Covering::Other });
                }
            }
            None
        };
        look().unwrap_or(Covering::Nothing)
    }

    pub fn has_compositor() -> bool {
        let owner = || -> Option<u32> {
            let (c, screen) = x11rb::connect(None).ok()?;
            let atom = c.intern_atom(false, format!("_NET_WM_CM_S{screen}").as_bytes()).ok()?.reply().ok()?.atom;
            let owner = c.get_selection_owner(atom).ok()?.reply().ok()?.owner;
            Some(owner)
        };
        owner().unwrap_or(0) != 0
    }

    /// Top-left and width of the window in front, in physical pixels.
    pub fn front_geometry() -> Option<(i32, i32, i32)> {
        let w = front().filter(|w| *w != 0)? as u32;
        let (c, screen) = x11rb::connect(None).ok()?;
        let root = c.setup().roots.get(screen)?.root;
        let g = c.get_geometry(w).ok()?.reply().ok()?;
        let at = c.translate_coordinates(w, root, 0, 0).ok()?.reply().ok()?;
        Some((at.dst_x as i32, at.dst_y as i32, g.width as i32))
    }
    pub fn focus(w: u64) {
        let Ok((c, screen)) = x11rb::connect(None) else { return };
        let Some(root) = c.setup().roots.get(screen).map(|s| s.root) else { return };
        let Some(atom) = c.intern_atom(false, b"_NET_ACTIVE_WINDOW").ok().and_then(|r| r.reply().ok()).map(|r| r.atom) else { return };
        // Source 2: a pager, which window managers obey at once.
        let ev = ClientMessageEvent::new(32, w as u32, atom, [2, 0, 0, 0, 0]);
        let _ = c.send_event(false, root, EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY, ev);
        let _ = c.flush();
    }
}

#[cfg(all(unix, not(target_os = "macos")))]
pub(crate) use platform::front_geometry;
