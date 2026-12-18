//! Routines: a task that worked once, saved as command lines and replayed
//! with no model, in milliseconds. Say its name ("morning setup") or one of
//! its trigger phrases to run it.

use crate::grammar::parse_line;
use crate::instant::normalize;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Routine {
    pub name: String,
    #[serde(default)]
    pub triggers: Vec<String>,
    pub lines: Vec<String>,
    #[serde(default)]
    pub created: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct RoutineBook {
    #[serde(default)]
    pub routines: Vec<Routine>,
    #[serde(skip)]
    path: Option<PathBuf>,
}

pub const MAX_ROUTINES: usize = 200;
pub const MAX_ROUTINE_LINES: usize = 100;

impl RoutineBook {
    pub fn load(path: &Path) -> Self {
        let mut book: RoutineBook = std::fs::read_to_string(path)
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default();
        book.path = Some(path.to_path_buf());
        book
    }

    pub fn save(&self) -> anyhow::Result<()> {
        if let Some(p) = &self.path {
            if let Some(d) = p.parent() {
                std::fs::create_dir_all(d)?;
            }
            std::fs::write(p, serde_json::to_string_pretty(self)?)?;
        }
        Ok(())
    }

    /// Add or replace a routine. Every line must parse; only acting and
    /// waiting lines are kept (no `done`, `say`…).
    pub fn upsert(&mut self, name: &str, triggers: Vec<String>, lines: &[String]) -> anyhow::Result<()> {
        let name = name.trim();
        anyhow::ensure!(!name.is_empty(), "a routine needs a name / la rutina necesita un nombre");
        let mut kept = Vec::new();
        for l in lines {
            match parse_line(l) {
                Ok(Some(c)) if c.is_mutating() || matches!(c, crate::grammar::Command::Wait { .. } | crate::grammar::Command::Move { .. }) => {
                    kept.push(c.to_line())
                }
                Ok(_) => {}
                Err(e) => anyhow::bail!("`{l}`: {e}"),
            }
        }
        anyhow::ensure!(!kept.is_empty(), "nothing to save / no hay nada que guardar");
        anyhow::ensure!(kept.len() <= MAX_ROUTINE_LINES, "too many lines / demasiadas líneas");
        let r = Routine {
            name: name.to_string(),
            triggers: triggers.into_iter().map(|t| t.trim().to_string()).filter(|t| !t.is_empty()).collect(),
            lines: kept,
            created: chrono::Local::now().format("%Y-%m-%d %H:%M").to_string(),
        };
        let key = normalize(name);
        if let Some(existing) = self.routines.iter_mut().find(|x| normalize(&x.name) == key) {
            *existing = r;
        } else {
            anyhow::ensure!(self.routines.len() < MAX_ROUTINES, "too many routines / demasiadas rutinas");
            self.routines.push(r);
        }
        Ok(())
    }

    pub fn remove(&mut self, name: &str) -> bool {
        let key = normalize(name);
        let before = self.routines.len();
        self.routines.retain(|r| normalize(&r.name) != key);
        before != self.routines.len()
    }

    /// The routine a phrase asks for: its name, a trigger, or
    /// "run <name>" / "ejecuta <name>" / "rutina <name>".
    pub fn matching(&self, phrase: &str) -> Option<&Routine> {
        let p = normalize(phrase);
        let p = ["run routine ", "run ", "ejecuta la rutina ", "ejecuta rutina ", "ejecuta ", "rutina ", "routine "]
            .iter()
            .find_map(|pre| p.strip_prefix(pre))
            .map(str::to_string)
            .unwrap_or(p);
        self.routines
            .iter()
            .find(|r| normalize(&r.name) == p || r.triggers.iter().any(|t| normalize(t) == p))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn save_and_match() {
        let dir = std::env::temp_dir().join(format!("ap-routines-{}", std::process::id()));
        let path = dir.join("routines.json");
        let mut b = RoutineBook::load(&path);
        b.upsert(
            "Morning setup",
            vec!["buenos días".into()],
            &["open \"Mail\"".into(), "say \"hi\"".into(), "press cmd+1".into(), "done".into()],
        )
        .unwrap();
        b.save().unwrap();
        let b = RoutineBook::load(&path);
        assert_eq!(b.matching("run morning setup").unwrap().lines, vec!["open \"Mail\"", "press cmd+1"]);
        assert!(b.matching("Buenos días!").is_some());
        assert!(b.matching("ejecuta morning setup").is_some());
        assert!(b.matching("open mail").is_none());
        let _ = std::fs::remove_dir_all(dir);
    }
}
