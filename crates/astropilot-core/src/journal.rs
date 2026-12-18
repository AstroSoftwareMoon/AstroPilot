//! Local timing logs (JSONL), never uploaded. `astropilot replay` reads them.

use crate::redact::redact;
use serde::{Deserialize, Serialize};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct Record {
    pub at_ms: u64,
    pub kind: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ms: Option<u64>,
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub fields: std::collections::BTreeMap<String, String>,
}

fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

impl Record {
    pub fn new(kind: &str) -> Self {
        Self { at_ms: now_ms(), kind: kind.into(), ..Default::default() }
    }
    pub fn text(mut self, t: &str) -> Self {
        self.text = Some(redact(t, &[]));
        self
    }
    pub fn ms(mut self, ms: u64) -> Self {
        self.ms = Some(ms);
        self
    }
    pub fn field(mut self, k: &str, v: &str) -> Self {
        self.fields.insert(k.into(), redact(v, &[]));
        self
    }
}

pub struct Journal {
    path: Option<PathBuf>,
    records: Vec<Record>,
}

impl Journal {
    pub fn new(dir: Option<&Path>, task_id: u64) -> Self {
        let path = dir.map(|d| {
            let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S");
            d.join(format!("{stamp}-{task_id}.jsonl"))
        });
        Self { path, records: Vec::new() }
    }

    pub fn push(&mut self, r: Record) {
        self.records.push(r);
    }

    pub fn flush(&mut self) {
        let Some(path) = &self.path else { return };
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
            for r in self.records.drain(..) {
                if let Ok(line) = serde_json::to_string(&r) {
                    let _ = writeln!(f, "{line}");
                }
            }
        }
    }
}

/// Read every record of one log.
pub fn read(path: &Path) -> anyhow::Result<Vec<Record>> {
    let text = std::fs::read_to_string(path)?;
    Ok(text.lines().filter_map(|l| serde_json::from_str(l).ok()).collect())
}

/// Newest log in a directory.
pub fn latest(dir: &Path) -> Option<PathBuf> {
    let mut entries: Vec<PathBuf> = std::fs::read_dir(dir)
        .ok()?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().map(|e| e == "jsonl").unwrap_or(false))
        .collect();
    entries.sort();
    entries.pop()
}

/// A plain-text timing table for one run.
pub fn table(records: &[Record]) -> String {
    let start = records.first().map(|r| r.at_ms).unwrap_or(0);
    let mut s = format!("{:>8}  {:<12} {:>7}  {}\n", "t (ms)", "event", "ms", "detail");
    for r in records {
        s.push_str(&format!(
            "{:>8}  {:<12} {:>7}  {}\n",
            r.at_ms.saturating_sub(start),
            r.kind,
            r.ms.map(|m| m.to_string()).unwrap_or_default(),
            r.text.clone().unwrap_or_else(|| r.fields.iter().map(|(k, v)| format!("{k}={v}")).collect::<Vec<_>>().join(" "))
        ));
    }
    s
}
