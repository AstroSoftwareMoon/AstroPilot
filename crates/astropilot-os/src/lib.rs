//! AstroPilot on a real computer: screen capture (xcap), input (enigo), the
//! app in front (active-win-pos-rs), opening apps and links, and the
//! watchdog that stops everything when you press **Esc twice** or take the
//! mouse back.

pub mod demo;
pub mod input;
pub mod screen;
pub mod watch;

pub use demo::{DemoExecutor, DemoScreen};
pub use input::DesktopExecutor;
pub use screen::{displays, DesktopScreen, DisplayInfo};
pub use watch::{Watchdog, WatchEvent};
