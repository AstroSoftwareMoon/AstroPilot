//! Platform identity and the "primary" modifier (⌘ on macOS, Ctrl elsewhere).

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Platform {
    Mac,
    Windows,
    Linux,
}

impl Platform {
    /// The platform this binary was compiled for.
    pub fn current() -> Self {
        if cfg!(target_os = "macos") {
            Platform::Mac
        } else if cfg!(target_os = "windows") {
            Platform::Windows
        } else {
            Platform::Linux
        }
    }

    /// The key that goes with shortcuts such as copy, paste and new tab.
    pub fn primary(self) -> &'static str {
        match self {
            Platform::Mac => "cmd",
            _ => "ctrl",
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Platform::Mac => "macOS",
            Platform::Windows => "Windows",
            Platform::Linux => "Linux",
        }
    }

    /// Replace the `primary` placeholder in a chord with the real modifier.
    pub fn resolve_chord(self, chord: &str) -> String {
        chord
            .split('+')
            .map(|k| if k == "primary" { self.primary() } else { k })
            .collect::<Vec<_>>()
            .join("+")
    }
}
