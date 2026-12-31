//! AstroPilot on a real computer: screen capture (xcap), input (enigo), the
//! app in front (active-win-pos-rs), opening apps and links, and the
//! watchdog that stops everything when you press **Esc twice** or take the
//! mouse back.

pub mod audio;
pub mod controls;
pub mod demo;
pub mod focus;
pub mod input;
pub mod screen;
pub mod watch;

pub use audio::{Clip, Recorder};
pub use controls::Controls;
pub use demo::{DemoExecutor, DemoScreen};
pub use focus::{can_be_transparent, Window};
pub use input::DesktopExecutor;
pub use screen::{displays, use_real_pixels, DesktopScreen, DisplayInfo};
pub use watch::{WatchEvent, Watchdog};
