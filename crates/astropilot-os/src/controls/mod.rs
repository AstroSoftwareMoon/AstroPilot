//! The controls of the window in front, read from the platform's
//! accessibility tree: AT-SPI on Linux, UI Automation on Windows, the
//! Accessibility API on macOS. It also acts on them without the pointer.
//!
//! Each platform module only has to provide `Backend`: `new`, `snapshot` and
//! `act`. It runs on its own thread because the platform handles must stay on
//! one, and because an app that hangs must not hang AstroPilot: a request that
//! takes too long abandons that thread and the next one starts a new one.

use astropilot_core::brain::ElementAction;
use astropilot_core::Element;
use std::sync::{mpsc, Mutex};
use std::time::Duration;
use tokio::sync::oneshot;

#[cfg(all(unix, not(target_os = "macos")))]
#[path = "linux.rs"]
mod platform;
#[cfg(target_os = "macos")]
#[path = "macos.rs"]
mod platform;
#[cfg(target_os = "windows")]
#[path = "windows.rs"]
mod platform;

/// Most nodes visited in one look, and how long a look may take.
pub(crate) const MAX_NODES: usize = 2500;
#[cfg_attr(target_os = "windows", allow(dead_code))]
pub(crate) const LOOK_BUDGET: Duration = Duration::from_millis(1000);
/// Controls kept from one look.
pub(crate) const MAX_ELEMENTS: usize = 300;

enum Request {
    Look(oneshot::Sender<Vec<Element>>),
    Act(Box<Element>, ElementAction, oneshot::Sender<anyhow::Result<bool>>),
}

#[derive(Default)]
pub struct Controls {
    worker: Mutex<Option<mpsc::Sender<Request>>>,
}

fn spawn() -> Option<mpsc::Sender<Request>> {
    let (tx, rx) = mpsc::channel::<Request>();
    std::thread::Builder::new()
        .name("astropilot-controls".into())
        .spawn(move || {
            let mut backend = match platform::Backend::new() {
                Ok(b) => b,
                Err(e) => {
                    tracing::info!("no accessibility tree: {e}");
                    return;
                }
            };
            for r in rx {
                match r {
                    Request::Look(reply) => {
                        let _ = reply.send(backend.snapshot());
                    }
                    Request::Act(el, action, reply) => {
                        let _ = reply.send(backend.act(&el, &action));
                    }
                }
            }
        })
        .ok()?;
    Some(tx)
}

impl Controls {
    pub fn new() -> Self {
        Self::default()
    }

    async fn ask<T>(&self, make: impl FnOnce(oneshot::Sender<T>) -> Request, wait: Duration) -> Option<T> {
        let (tx, rx) = oneshot::channel();
        {
            let mut w = self.worker.lock().unwrap();
            if w.is_none() {
                *w = spawn();
            }
            if w.as_ref()?.send(make(tx)).is_err() {
                *w = None; // the platform has no tree; try again next time
                return None;
            }
        }
        match tokio::time::timeout(wait, rx).await {
            Ok(r) => r.ok(),
            Err(_) => {
                *self.worker.lock().unwrap() = None;
                None
            }
        }
    }

    /// The controls of the window in front, numbered from 1.
    pub async fn look(&self) -> Vec<Element> {
        self.ask(Request::Look, Duration::from_millis(1400)).await.unwrap_or_default()
    }

    /// Act without the pointer. `Ok(false)` means this control cannot be
    /// acted on this way. The control must still be what it was in the look.
    pub async fn act(&self, el: &Element, action: &ElementAction) -> anyhow::Result<bool> {
        let (el, action) = (Box::new(el.clone()), action.clone());
        match self.ask(|tx| Request::Act(el, action, tx), Duration::from_secs(3)).await {
            Some(r) => r,
            // A press that opens a dialog can keep the app from answering
            // until the dialog closes: it did happen, do not repeat it.
            None => Ok(true),
        }
    }
}

/// Is the element still the one the user was shown?
pub(crate) fn same(el: &Element, role: &str, name: &str) -> anyhow::Result<()> {
    anyhow::ensure!(el.role == role && el.name == name, "the control changed: it is now {role} \"{name}\" / el control cambió");
    Ok(())
}

/// Keep what can be acted on and give it numbers.
pub(crate) fn number<H>(found: Vec<(Element, H)>) -> (Vec<Element>, Vec<H>) {
    let mut elements = Vec::new();
    let mut handles = Vec::new();
    for (mut e, h) in found {
        let (_, _, w, ht) = e.rect;
        if w < 3 || ht < 3 || (e.name.trim().is_empty() && !e.editable) || elements.len() >= MAX_ELEMENTS {
            continue;
        }
        e.id = elements.len() as u32 + 1;
        elements.push(e);
        handles.push(h);
    }
    (elements, handles)
}
