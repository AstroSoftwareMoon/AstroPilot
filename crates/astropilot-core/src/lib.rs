//! # AstroPilot core
//!
//! The brain of AstroPilot, written in Rust: the line-command grammar, the
//! bilingual (English/Spanish) instant commands, the safety gate, streaming
//! model providers, the agent loop, routines, local timing logs and the
//! GitHub update check. It has no platform code: screens, input and
//! confirmations are traits the CLI and the desktop app implement.

pub mod brain;
pub mod config;
pub mod elements;
pub mod frame;
pub mod grammar;
pub mod i18n;
pub mod instant;
pub mod journal;
pub mod keys;
pub mod mode;
pub mod platform;
pub mod prompt;
pub mod providers;
pub mod redact;
pub mod routines;
pub mod safety;
pub mod stt;
pub mod update;

pub use brain::{Brain, BrainSettings, ConfirmRequest, Confirmer, Event, Executor, Outcome, OutcomeKind, Screen};
pub use elements::{Element, ElementRef};
pub use frame::Frame;
pub use grammar::{Command, MouseButton};
pub use i18n::Lang;
pub use mode::Mode;
pub use platform::Platform;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
