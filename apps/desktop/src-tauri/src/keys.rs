//! API keys live in the OS keychain (macOS Keychain, Windows Credential
//! Manager, Secret Service on Linux), never in files or logs.

use astropilot_core::providers::{Credentials, VENDORS};

const SERVICE: &str = "dev.astrosoftware.AstroPilot";

pub fn save(vendor: &str, key: &str) -> anyhow::Result<()> {
    anyhow::ensure!(VENDORS.iter().any(|v| v.id == vendor), "unknown provider {vendor}");
    keyring::Entry::new(SERVICE, vendor)?.set_password(key)?;
    Ok(())
}

pub fn delete(vendor: &str) -> anyhow::Result<()> {
    match keyring::Entry::new(SERVICE, vendor)?.delete_credential() {
        Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
        Err(e) => Err(e.into()),
    }
}

/// Keys from the keychain, with the environment as a fallback.
pub fn load_all() -> Credentials {
    let mut c = Credentials::from_env();
    for v in VENDORS.iter().filter(|v| v.key_env.is_some()) {
        if let Ok(e) = keyring::Entry::new(SERVICE, v.id) {
            if let Ok(k) = e.get_password() {
                if !k.trim().is_empty() {
                    c.keys.insert(v.id.to_string(), k);
                }
            }
        }
    }
    c
}
