//! What the app keeps between commands, and what it saves to disk.

use astropilot_core::config::{self, Config};
use astropilot_core::providers::Credentials;
use astropilot_core::routines::RoutineBook;
use astropilot_core::update::ReleaseInfo;
use astropilot_core::{Executor, Mode, OutcomeKind, Screen};
use astropilot_os::{DesktopExecutor, DesktopScreen, Recorder, Watchdog, Window};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::atomic::AtomicU64;
use std::sync::{Arc, Mutex};
use tauri::menu::MenuItem;
use tauri::Wry;
use tokio_util::sync::CancellationToken;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HistoryItem {
    pub at: String,
    pub text: String,
    pub mode: Mode,
    pub outcome: OutcomeKind,
    pub summary: String,
    pub lines: Vec<String>,
    pub ms: u64,
}

impl HistoryItem {
    pub fn new(text: &str, mode: Mode, outcome: OutcomeKind, summary: &str, lines: Vec<String>, ms: u64) -> Self {
        Self { at: chrono_now(), text: astropilot_core::redact::redact(text, &[]), mode, outcome, summary: summary.to_string(), lines, ms }
    }
}

fn chrono_now() -> String {
    // RFC 3339 without pulling chrono into the app crate.
    let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    secs.to_string()
}

fn history_path() -> std::path::PathBuf {
    config::data_dir().join("history.json")
}

pub fn load_history() -> Vec<HistoryItem> {
    std::fs::read_to_string(history_path()).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
}

pub fn save_history(h: &[HistoryItem]) -> anyhow::Result<()> {
    let p = history_path();
    if let Some(d) = p.parent() {
        std::fs::create_dir_all(d)?;
    }
    std::fs::write(p, serde_json::to_string(h)?)?;
    Ok(())
}

/// App-only settings (not in config.toml).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct AppFile {
    #[serde(default)]
    pub onboarded: bool,
    #[serde(default)]
    pub skipped_version: Option<String>,
}

impl AppFile {
    fn path() -> std::path::PathBuf {
        config::data_dir().join("app.json")
    }
    pub fn load() -> Self {
        std::fs::read_to_string(Self::path()).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
    }
    pub fn save(&self) -> anyhow::Result<()> {
        let p = Self::path();
        if let Some(d) = p.parent() {
            std::fs::create_dir_all(d)?;
        }
        std::fs::write(p, serde_json::to_string_pretty(self)?)?;
        Ok(())
    }
}

pub struct AppState {
    pub cfg: Mutex<Config>,
    pub keys: Mutex<Credentials>,
    pub current: Mutex<Option<CancellationToken>>,
    pub confirms: Mutex<HashMap<u64, tokio::sync::oneshot::Sender<bool>>>,
    pub history: Mutex<Vec<HistoryItem>>,
    pub routines: Arc<Mutex<RoutineBook>>,
    pub update: Mutex<Option<ReleaseInfo>>,
    pub notified_version: Mutex<Option<String>>,
    pub app_file: Mutex<AppFile>,
    pub screen_impl: Arc<DesktopScreen>,
    pub screen: Arc<dyn Screen>,
    executor: Mutex<Option<Arc<DesktopExecutor>>>,
    pub last_input: Arc<AtomicU64>,
    pub watchdog: Mutex<Option<Watchdog>>,
    /// The window you were in before AstroPilot came to the front.
    target: Mutex<Option<Window>>,
    pub recorder: Mutex<Option<Recorder>>,
    pub hotkey_at: Mutex<Option<std::time::Instant>>,
    pub tray_update_item: Mutex<Option<MenuItem<Wry>>>,
}

impl AppState {
    pub fn new(cfg: Config) -> Self {
        let screen = Arc::new(DesktopScreen::new(cfg.display, cfg.frame_width));
        let routines = Arc::new(Mutex::new(RoutineBook::load(&config::routines_path())));
        Self {
            keys: Mutex::new(Credentials::default()),
            current: Mutex::new(None),
            confirms: Mutex::new(HashMap::new()),
            history: Mutex::new(load_history()),
            routines,
            update: Mutex::new(None),
            notified_version: Mutex::new(None),
            app_file: Mutex::new(AppFile::load()),
            screen_impl: screen.clone(),
            screen,
            executor: Mutex::new(None),
            last_input: Arc::new(AtomicU64::new(0)),
            watchdog: Mutex::new(None),
            target: Mutex::new(None),
            recorder: Mutex::new(None),
            hotkey_at: Mutex::new(None),
            tray_update_item: Mutex::new(None),
            cfg: Mutex::new(cfg),
        }
    }

    /// Call before AstroPilot takes the focus.
    pub fn remember_target(&self) {
        // Not our own window: that would be remembering ourselves.
        let ours = self.screen.front_app().map(|a| a.to_lowercase().contains("astropilot")).unwrap_or(false);
        if !ours {
            *self.target.lock().unwrap() = Window::in_front();
        }
    }

    pub fn focus_target(&self) {
        if let Some(w) = *self.target.lock().unwrap() {
            w.focus();
        }
    }

    /// Turn "moving the mouse takes over" on or off; returns what it was.
    pub fn watch_takeover(&self, on: bool) -> bool {
        self.watchdog.lock().unwrap().as_ref().map(|w| w.takeover.swap(on, std::sync::atomic::Ordering::Relaxed)).unwrap_or(false)
    }

    /// The input poster, created on first use (macOS asks for Accessibility then).
    pub fn executor(&self) -> anyhow::Result<Arc<dyn Executor>> {
        let mut g = self.executor.lock().unwrap();
        if let Some(e) = &*g {
            return Ok(e.clone());
        }
        // Share the "last own input" clock with the watchdog.
        let e = Arc::new(DesktopExecutor::with_clock(self.last_input.clone())?.with_controls(self.screen_impl.controls()));
        *g = Some(e.clone());
        Ok(e)
    }
}
