//! The watchdog: **Esc twice within one second stops everything**, and in
//! Drive mode, moving the mouse or typing yourself takes over.
//! It polls the keyboard and pointer on its own thread (device_query), and
//! ignores the input AstroPilot itself posts.

use crate::input::now_ms;
use crate::screen::pack;
use device_query::{DeviceQuery, DeviceState, Keycode};
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WatchEvent {
    /// Esc was pressed twice within a second.
    Stop,
    /// The user moved the mouse or typed while AstroPilot was acting.
    TakeOver,
}

pub const DOUBLE_ESC: Duration = Duration::from_millis(1000);
/// Pointer movement (points) that counts as the user taking over.
pub const TAKEOVER_PX: i32 = 24;
/// Our own input is ignored for this long after we post it.
pub const OWN_INPUT_GRACE_MS: u64 = 350;

pub struct Watchdog {
    /// Report take-overs (Drive mode while a task runs).
    pub takeover: Arc<AtomicBool>,
    running: Arc<AtomicBool>,
}

impl Watchdog {
    /// Start watching. `on_event` runs on the watchdog thread. Returns `None`
    /// when the keyboard cannot be read (for example no X display).
    pub fn start(pointer: Arc<AtomicI64>, last_own_input: Arc<AtomicU64>, on_event: impl Fn(WatchEvent) + Send + 'static) -> Option<Self> {
        let takeover = Arc::new(AtomicBool::new(false));
        let running = Arc::new(AtomicBool::new(true));
        let (t, r) = (takeover.clone(), running.clone());
        let (ok_tx, ok_rx) = std::sync::mpsc::channel();
        std::thread::Builder::new()
            .name("astropilot-watchdog".into())
            .spawn(move || {
                let Some(dev) = DeviceState::checked_new() else {
                    let _ = ok_tx.send(false);
                    return;
                };
                let _ = ok_tx.send(true);
                let mut last_esc: Option<Instant> = None;
                let mut esc_down = false;
                let mut keys_before: Vec<Keycode> = Vec::new();
                let mut buttons_before: Vec<bool> = Vec::new();
                let mut previous_look = 0;
                let mut anchor: Option<(i32, i32)> = None;
                while r.load(Ordering::Relaxed) {
                    let this_look = now_ms();
                    let keys = dev.get_keys();
                    let mouse = dev.get_mouse();
                    let (x, y) = mouse.coords;
                    pointer.store(pack(x, y), Ordering::Relaxed);
                    let own = is_own(last_own_input.load(Ordering::Relaxed), previous_look, now_ms());

                    let esc = keys.contains(&Keycode::Escape);
                    if esc && !esc_down {
                        let now = Instant::now();
                        if last_esc.map(|t| now.duration_since(t) <= DOUBLE_ESC).unwrap_or(false) {
                            on_event(WatchEvent::Stop);
                            last_esc = None;
                        } else {
                            last_esc = Some(now);
                        }
                    }
                    esc_down = esc;

                    // Where the pointer was left after our own last action (or
                    // before the user started moving): any distance from
                    // there, fast or slow, is the user.
                    let watching = t.load(Ordering::Relaxed);
                    if own || !watching {
                        anchor = Some((x, y));
                    } else {
                        let (ax, ay) = *anchor.get_or_insert((x, y));
                        let moved = (ax - x).abs() + (ay - y).abs() > TAKEOVER_PX;
                        let typed = keys.iter().any(|k| !keys_before.contains(k) && *k != Keycode::Escape);
                        // Pressed just now, not merely down: AstroPilot can be
                        // holding a button itself.
                        let clicked = mouse.button_pressed.iter().enumerate().any(|(i, b)| *b && buttons_before.get(i) != Some(&true));
                        if moved || typed || clicked {
                            tracing::info!(
                                "take-over: moved={moved} ({ax},{ay} → {x},{y}) typed={typed} {keys:?} clicked={clicked} {:?}",
                                mouse.button_pressed
                            );
                            t.store(false, Ordering::Relaxed);
                            on_event(WatchEvent::TakeOver);
                        }
                    }
                    keys_before = keys;
                    buttons_before = mouse.button_pressed;
                    previous_look = this_look;
                    std::thread::sleep(Duration::from_millis(25));
                }
            })
            .ok()?;
        if ok_rx.recv_timeout(Duration::from_secs(3)).unwrap_or(false) {
            Some(Self { takeover, running })
        } else {
            None
        }
    }
}

/// Could what we see now be our own doing? Yes while we act and shortly
/// after, and also when we acted at any time since the previous look: a busy
/// display server can hold a look back for longer than any fixed grace.
fn is_own(last_own_input: u64, previous_look: u64, now: u64) -> bool {
    last_own_input >= previous_look || now.saturating_sub(last_own_input) < OWN_INPUT_GRACE_MS
}

impl Drop for Watchdog {
    fn drop(&mut self) {
        self.running.store(false, Ordering::Relaxed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn own_input() {
        assert!(is_own(u64::MAX, 100, 5_000), "while acting");
        assert!(is_own(1_000, 1_200, 1_300), "just after");
        assert!(is_own(1_000, 900, 3_000), "the look before was before we acted");
        assert!(!is_own(1_000, 2_975, 3_000), "long ago: this is the user");
        assert!(!is_own(0, 975, 1_000), "never acted");
    }
}
