//! `config.toml` and where AstroPilot keeps its files.
//!
//! | OS      | Config                                             | Data (runs, routines)                         |
//! |---------|----------------------------------------------------|-----------------------------------------------|
//! | Linux   | `~/.config/astropilot/config.toml`                 | `~/.local/share/astropilot/`                  |
//! | macOS   | `~/Library/Application Support/dev.astrosoftware.AstroPilot/` | same                               |
//! | Windows | `%APPDATA%\AstroSoftware\AstroPilot\config\`       | `%APPDATA%\AstroSoftware\AstroPilot\data\`    |

use crate::i18n::Lang;
use crate::mode::Mode;
use crate::safety::{GateConfig, DEFAULT_PROTECTED};
use directories::ProjectDirs;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    /// The planner, `vendor:model`.
    pub provider: String,
    /// Tried in order when the planner fails to answer.
    pub fallbacks: Vec<String>,
    /// Speech to text, `vendor:model` (`openai:gpt-4o-mini-transcribe`,
    /// `groq:whisper-large-v3-turbo`, `local:` for a whisper.cpp server).
    pub stt: String,
    pub stt_language: String,
    pub mode: Mode,
    /// Drive mode moves your real pointer: it must be allowed once.
    pub allow_drive: bool,
    pub lang: Option<Lang>,
    pub max_steps: u32,
    pub max_actions: u32,
    pub confirmations: bool,
    pub confirm_timeout_s: u64,
    pub protected_apps: Vec<String>,
    pub allowed_apps: Vec<String>,
    /// Width the screenshot is scaled to before it is sent.
    pub frame_width: u32,
    /// Which display to capture (0 = primary).
    pub display: usize,
    pub instant_commands: bool,
    pub speak_replies: bool,
    pub check_updates: bool,
    pub include_prereleases: bool,
    /// Global shortcut for the command bar / push to talk.
    pub hotkey: String,
    /// Keep timing logs under the data folder.
    pub keep_logs: bool,
    pub app_notes: HashMap<String, Vec<String>>,
    pub base_urls: HashMap<String, String>,
    /// Privacy notice accepted for these destinations.
    pub consented: Vec<String>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            provider: "demo".into(),
            fallbacks: Vec::new(),
            stt: "openai:gpt-4o-mini-transcribe".into(),
            stt_language: String::new(),
            mode: Mode::DryRun,
            allow_drive: false,
            lang: None,
            max_steps: 12,
            max_actions: 60,
            confirmations: true,
            confirm_timeout_s: 30,
            protected_apps: DEFAULT_PROTECTED.iter().map(|s| s.to_string()).collect(),
            allowed_apps: Vec::new(),
            frame_width: 1280,
            display: 0,
            instant_commands: true,
            speak_replies: false,
            check_updates: true,
            include_prereleases: false,
            hotkey: "CommandOrControl+Shift+Space".into(),
            keep_logs: true,
            app_notes: HashMap::new(),
            base_urls: HashMap::new(),
            consented: Vec::new(),
        }
    }
}

pub fn dirs() -> Option<ProjectDirs> {
    ProjectDirs::from("dev", "AstroSoftware", "AstroPilot")
}

pub fn config_path() -> PathBuf {
    if let Ok(p) = std::env::var("ASTROPILOT_CONFIG") {
        return PathBuf::from(p);
    }
    dirs().map(|d| d.config_dir().join("config.toml")).unwrap_or_else(|| PathBuf::from("astropilot.toml"))
}

pub fn data_dir() -> PathBuf {
    if let Ok(p) = std::env::var("ASTROPILOT_DATA_DIR") {
        return PathBuf::from(p);
    }
    dirs().map(|d| d.data_dir().to_path_buf()).unwrap_or_else(|| PathBuf::from(".astropilot"))
}

pub fn runs_dir() -> PathBuf {
    data_dir().join("runs")
}

pub fn routines_path() -> PathBuf {
    data_dir().join("routines.json")
}

impl Config {
    pub fn load() -> Self {
        Self::load_from(&config_path())
    }

    pub fn load_from(path: &std::path::Path) -> Self {
        match std::fs::read_to_string(path) {
            Ok(t) => toml::from_str(&t).unwrap_or_else(|e| {
                tracing::warn!("{}: {e}; using defaults", path.display());
                Config::default()
            }),
            Err(_) => Config::default(),
        }
    }

    pub fn save(&self) -> anyhow::Result<()> {
        let p = config_path();
        if let Some(d) = p.parent() {
            std::fs::create_dir_all(d)?;
        }
        std::fs::write(&p, toml::to_string_pretty(self)?)?;
        Ok(())
    }

    pub fn lang(&self) -> Lang {
        self.lang.unwrap_or_else(Lang::from_env)
    }

    pub fn gate(&self) -> GateConfig {
        GateConfig {
            confirmations: self.confirmations,
            protected_apps: self.protected_apps.clone(),
            allowed_apps: self.allowed_apps.clone(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_and_partial() {
        let c = Config::default();
        let t = toml::to_string_pretty(&c).unwrap();
        let back: Config = toml::from_str(&t).unwrap();
        assert_eq!(back.provider, "demo");
        let partial: Config = toml::from_str("provider = \"ollama:llava\"\nmode = \"guide\"\nlang = \"es\"").unwrap();
        assert_eq!(partial.mode, Mode::Guide);
        assert_eq!(partial.lang, Some(Lang::Es));
        assert_eq!(partial.max_steps, 12);
    }
}
