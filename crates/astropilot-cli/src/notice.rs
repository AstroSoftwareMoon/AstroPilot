//! "A new version is available" on the command line. Checks GitHub at most
//! once a day (cached in the data folder) and never blocks for long.

use crate::ui;
use astropilot_core::config::{self, Config};
use astropilot_core::update::{self, ReleaseInfo};
use astropilot_core::Lang;
use serde::{Deserialize, Serialize};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

#[derive(Serialize, Deserialize, Default)]
struct Cache {
    checked_at: u64,
    latest: Option<ReleaseInfo>,
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

pub fn print_release(r: &ReleaseInfo, l: Lang) {
    eprintln!(
        "\n{} {} {} → {}",
        ui::cyan("⬆"),
        ui::bold(l.t("A new version of AstroPilot is available:", "Hay una nueva versión de AstroPilot:")),
        ui::dim(&format!("v{}", update::CURRENT)),
        ui::green(&format!("v{}", r.version))
    );
    let os = if cfg!(target_os = "windows") {
        "windows"
    } else if cfg!(target_os = "macos") {
        "macos"
    } else {
        "linux"
    };
    if let Some(a) = update::pick_asset(r, os, std::env::consts::ARCH) {
        eprintln!("  {} {}", l.t("download:", "descarga:"), a.url);
    }
    eprintln!("  {} {}", l.t("release notes:", "notas:"), r.url);
}

/// Print the notice if a newer release exists (cached for a day).
pub async fn maybe_print(cfg: &Config, l: Lang) {
    if !cfg.check_updates || std::env::var_os("ASTROPILOT_NO_UPDATE_CHECK").is_some() {
        return;
    }
    let path = config::data_dir().join("update-check.json");
    let mut cache: Cache = std::fs::read_to_string(&path).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
    if now().saturating_sub(cache.checked_at) > 24 * 3600 {
        let client = astropilot_core::providers::http_client();
        if let Ok(Ok(latest)) = tokio::time::timeout(Duration::from_secs(4), update::check(&client, "0.0.0", cfg.include_prereleases)).await
        {
            cache = Cache { checked_at: now(), latest };
            if let Some(d) = path.parent() {
                let _ = std::fs::create_dir_all(d);
            }
            let _ = std::fs::write(&path, serde_json::to_string(&cache).unwrap_or_default());
        }
    }
    if let Some(r) = &cache.latest {
        if update::is_newer(&r.version, update::CURRENT) {
            print_release(r, l);
        }
    }
}
