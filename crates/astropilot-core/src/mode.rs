//! How AstroPilot acts.

use serde::{Deserialize, Serialize};
use std::fmt;
use std::str::FromStr;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default, Hash)]
#[serde(rename_all = "kebab-case")]
pub enum Mode {
    /// Plans and shows where it would act. Posts nothing.
    #[default]
    DryRun,
    /// Acts with real input, then puts your pointer back exactly where it was
    /// and gives focus back to the app you were in.
    Background,
    /// Uses the real mouse and keyboard like a person; you move to take over.
    Drive,
    /// Explains, points and draws on the overlay. Never clicks or types.
    Guide,
}

impl Mode {
    pub const ALL: [Mode; 4] = [Mode::DryRun, Mode::Background, Mode::Drive, Mode::Guide];

    pub fn as_str(self) -> &'static str {
        match self {
            Mode::DryRun => "dry-run",
            Mode::Background => "background",
            Mode::Drive => "drive",
            Mode::Guide => "guide",
        }
    }

    /// Posts real input to the computer.
    pub fn acts(self) -> bool {
        matches!(self, Mode::Background | Mode::Drive)
    }
}

impl fmt::Display for Mode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for Mode {
    type Err = String;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.trim().to_lowercase().as_str() {
            "dry-run" | "dryrun" | "dry" | "simulacion" | "simulación" | "prueba" => Ok(Mode::DryRun),
            "background" | "bg" | "segundo-plano" | "fondo" => Ok(Mode::Background),
            "drive" | "live" | "conducir" | "control" => Ok(Mode::Drive),
            "guide" | "guia" | "guía" => Ok(Mode::Guide),
            o => Err(format!("unknown mode `{o}` (dry-run, background, drive, guide)")),
        }
    }
}
