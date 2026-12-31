//! Remember the window you were working in and give it the focus back after
//! AstroPilot had to ask something. Without this, the next keystrokes would
//! go to AstroPilot's own window.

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
    #[link(name = "user32")]
    extern "system" {
        fn GetForegroundWindow() -> isize;
        fn SetForegroundWindow(hwnd: isize) -> i32;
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
    use accessibility_sys::*;
    use core_foundation::base::{CFType, TCFType};
    use core_foundation::boolean::CFBoolean;
    use core_foundation::string::CFString;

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
    use x11rb::connection::Connection;
    use x11rb::protocol::xproto::{AtomEnum, ClientMessageEvent, ConnectionExt, EventMask};

    pub fn front() -> Option<u64> {
        let (c, screen) = x11rb::connect(None).ok()?;
        let root = c.setup().roots.get(screen)?.root;
        let atom = c.intern_atom(false, b"_NET_ACTIVE_WINDOW").ok()?.reply().ok()?.atom;
        let r = c.get_property(false, root, atom, AtomEnum::WINDOW, 0, 1).ok()?.reply().ok()?;
        let w = r.value32()?.next()?;
        Some(w as u64)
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
