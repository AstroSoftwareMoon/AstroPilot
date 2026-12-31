//! Screen capture with xcap: macOS, Windows and Linux (X11; Wayland through
//! the desktop portal where available).

use crate::controls::Controls;
use astropilot_core::{Element, Frame, Screen};
use async_trait::async_trait;
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::Arc;

#[derive(Debug, Clone)]
pub struct DisplayInfo {
    pub index: usize,
    pub name: String,
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    pub scale: f32,
    pub primary: bool,
}

/// Every display, primary first.
pub fn displays() -> anyhow::Result<Vec<DisplayInfo>> {
    let mut out = Vec::new();
    for m in xcap::Monitor::all()? {
        out.push(DisplayInfo {
            index: 0,
            name: m.friendly_name().or_else(|_| m.name()).unwrap_or_else(|_| "Display".into()),
            x: m.x().unwrap_or(0),
            y: m.y().unwrap_or(0),
            width: m.width().unwrap_or(0),
            height: m.height().unwrap_or(0),
            scale: m.scale_factor().unwrap_or(1.0),
            primary: m.is_primary().unwrap_or(false),
        });
    }
    out.sort_by_key(|d| !d.primary);
    for (i, d) in out.iter_mut().enumerate() {
        d.index = i;
    }
    Ok(out)
}

fn monitor(index: usize) -> anyhow::Result<xcap::Monitor> {
    let mut all = xcap::Monitor::all()?;
    anyhow::ensure!(!all.is_empty(), "no display found / no se encontró ninguna pantalla");
    all.sort_by_key(|m| !m.is_primary().unwrap_or(false));
    let i = index.min(all.len() - 1);
    Ok(all.swap_remove(i))
}

/// Size and top-left of a display in the units the pointer uses: points on
/// macOS, physical pixels on Windows and X11 (where xcap divides them by the
/// scale, which would send clicks to the wrong place on HiDPI screens).
fn pointer_units(m: &xcap::Monitor, pixels: (u32, u32)) -> ((u32, u32), (i32, i32)) {
    let at = (m.x().unwrap_or(0), m.y().unwrap_or(0));
    if cfg!(target_os = "macos") {
        return ((m.width().unwrap_or(pixels.0), m.height().unwrap_or(pixels.1)), at);
    }
    let k = if cfg!(target_os = "linux") { m.scale_factor().unwrap_or(1.0) as f64 } else { 1.0 };
    (pixels, ((at.0 as f64 * k).round() as i32, (at.1 as f64 * k).round() as i32))
}

/// Call once at start: without it Windows hands a scaled, blurry coordinate
/// system to the command line.
pub fn use_real_pixels() {
    #[cfg(target_os = "windows")]
    {
        #[link(name = "user32")]
        extern "system" {
            fn SetProcessDpiAwarenessContext(context: isize) -> i32;
        }
        const PER_MONITOR_AWARE_V2: isize = -4;
        unsafe { SetProcessDpiAwarenessContext(PER_MONITOR_AWARE_V2) };
    }
}

/// The real screen.
pub struct DesktopScreen {
    pub display: usize,
    pub max_width: u32,
    /// Latest pointer position from the watchdog (packed x<<32 | y), or i64::MIN.
    pointer: Arc<AtomicI64>,
    controls: Arc<Controls>,
}

impl DesktopScreen {
    pub fn new(display: usize, max_width: u32) -> Self {
        Self { display, max_width, pointer: Arc::new(AtomicI64::new(i64::MIN)), controls: Arc::new(Controls::new()) }
    }

    /// The accessibility tree this screen reads, for an executor to act on.
    pub fn controls(&self) -> Arc<Controls> {
        self.controls.clone()
    }

    /// Share the pointer cell with a [`crate::Watchdog`].
    pub fn pointer_cell(&self) -> Arc<AtomicI64> {
        self.pointer.clone()
    }
}

pub(crate) fn pack(x: i32, y: i32) -> i64 {
    ((x as i64) << 32) | (y as u32 as i64)
}

pub(crate) fn unpack(v: i64) -> Option<(i32, i32)> {
    (v != i64::MIN).then_some(((v >> 32) as i32, v as i32))
}

#[async_trait]
impl Screen for DesktopScreen {
    async fn capture(&self) -> anyhow::Result<Frame> {
        let display = self.display;
        let max_width = self.max_width;
        tokio::task::spawn_blocking(move || {
            let m = monitor(display)?;
            let img = m.capture_image().map_err(|e| {
                anyhow::anyhow!(
                    "{e}. On macOS allow Screen Recording for AstroPilot; on Linux Wayland use an X11 session or the portal / En macOS permite Grabación de pantalla"
                )
            })?;
            let (size, origin) = pointer_units(&m, (img.width(), img.height()));
            Frame::from_rgba(img, size.0, size.1, origin, max_width)
        })
        .await?
    }

    async fn elements(&self) -> Vec<Element> {
        self.controls.look().await
    }

    fn front_app(&self) -> Option<String> {
        active_win_pos_rs::get_active_window().ok().map(|w| w.app_name).filter(|n| !n.is_empty())
    }

    fn pointer(&self) -> Option<(i32, i32)> {
        unpack(self.pointer.load(Ordering::Relaxed))
    }
}
