//! Key names: one spelling for every key, whatever the model or the user wrote.

use thiserror::Error;

#[derive(Debug, Clone, Error, PartialEq, Eq)]
pub enum KeyError {
    #[error("unknown key `{0}`")]
    Unknown(String),
    #[error("empty key chord")]
    Empty,
    #[error("a chord needs one key that is not a modifier: `{0}`")]
    OnlyModifiers(String),
}

pub const MODIFIERS: &[&str] = &["cmd", "ctrl", "alt", "shift", "primary"];

const NAMED: &[&str] = &[
    "enter",
    "escape",
    "tab",
    "space",
    "backspace",
    "delete",
    "up",
    "down",
    "left",
    "right",
    "home",
    "end",
    "pageup",
    "pagedown",
    "insert",
    "capslock",
    "printscreen",
    "menu",
    "volumeup",
    "volumedown",
    "mute",
    "playpause",
];

/// Normalise one key name: `Command` → `cmd`, `Return` → `enter`, `Esc` → `escape`.
pub fn normalize_key(raw: &str) -> Result<String, KeyError> {
    let k = raw.trim().to_lowercase();
    let k = k.trim_matches(|c| c == '"' || c == '\'' || c == '`');
    if k.is_empty() {
        return Err(KeyError::Empty);
    }
    let mapped = match k {
        "cmd" | "command" | "meta" | "super" | "win" | "windows" | "⌘" => "cmd",
        "ctrl" | "control" | "ctl" | "⌃" | "control_l" | "control_r" => "ctrl",
        "alt" | "option" | "opt" | "⌥" | "altgr" => "alt",
        "shift" | "⇧" => "shift",
        "primary" | "mod" => "primary",
        "enter" | "return" | "ret" | "↩" | "intro" => "enter",
        "esc" | "escape" => "escape",
        "tab" | "⇥" | "tabulador" => "tab",
        "space" | "spacebar" | "espacio" => "space",
        "backspace" | "back_space" | "⌫" | "retroceso" => "backspace",
        "delete" | "del" | "forwarddelete" | "suprimir" | "supr" | "⌦" => "delete",
        "up" | "arrowup" | "uparrow" | "arriba" | "↑" => "up",
        "down" | "arrowdown" | "downarrow" | "abajo" | "↓" => "down",
        "left" | "arrowleft" | "leftarrow" | "izquierda" | "←" => "left",
        "right" | "arrowright" | "rightarrow" | "derecha" | "→" => "right",
        "pgup" | "page_up" | "pageup" => "pageup",
        "pgdn" | "pgdown" | "page_down" | "pagedown" => "pagedown",
        "ins" | "insert" => "insert",
        "plus" => "=",
        "minus" | "hyphen" => "-",
        other => other,
    };
    if MODIFIERS.contains(&mapped) || NAMED.contains(&mapped) {
        return Ok(mapped.to_string());
    }
    if let Some(n) = mapped.strip_prefix('f') {
        if let Ok(n) = n.parse::<u8>() {
            if (1..=24).contains(&n) {
                return Ok(mapped.to_string());
            }
        }
    }
    let mut chars = mapped.chars();
    if let (Some(c), None) = (chars.next(), chars.next()) {
        if !c.is_control() && !c.is_whitespace() {
            return Ok(c.to_string());
        }
    }
    Err(KeyError::Unknown(raw.trim().to_string()))
}

/// Parse `cmd+shift+t` (also `cmd-shift-t` and `Ctrl + C`) into normalised keys,
/// modifiers first, in a stable order.
pub fn parse_chord(raw: &str) -> Result<Vec<String>, KeyError> {
    let raw = raw.trim();
    if raw.is_empty() {
        return Err(KeyError::Empty);
    }
    // A lone "+" or "-" is a key, not a separator.
    if raw == "+" || raw == "-" {
        return Ok(vec![if raw == "+" { "=".into() } else { "-".into() }]);
    }
    let parts: Vec<&str> = if raw.contains('+') {
        split_keep_trailing(raw, '+')
    } else if raw.contains('-') && raw.len() > 2 {
        split_keep_trailing(raw, '-')
    } else {
        vec![raw]
    };
    let mut mods = Vec::new();
    let mut keys = Vec::new();
    for p in parts {
        let k = normalize_key(p)?;
        if MODIFIERS.contains(&k.as_str()) {
            if !mods.contains(&k) {
                mods.push(k);
            }
        } else {
            keys.push(k);
        }
    }
    if keys.is_empty() {
        // A modifier alone ("press shift") is allowed: it taps that key.
        if mods.len() == 1 {
            return Ok(mods);
        }
        return Err(KeyError::OnlyModifiers(raw.to_string()));
    }
    let order = ["primary", "cmd", "ctrl", "alt", "shift"];
    mods.sort_by_key(|m| order.iter().position(|o| o == m).unwrap_or(9));
    mods.extend(keys);
    Ok(mods)
}

/// Split on `sep`, but keep a trailing separator as a key (`cmd++` → `cmd`, `+`).
fn split_keep_trailing(raw: &str, sep: char) -> Vec<&str> {
    let mut out: Vec<&str> = raw.split(sep).map(str::trim).collect();
    if raw.ends_with(sep) && raw.len() > 1 {
        out.retain(|s| !s.is_empty());
        out.push(if sep == '+' { "=" } else { "-" });
    } else {
        out.retain(|s| !s.is_empty());
    }
    out
}

pub fn chord_to_string(keys: &[String]) -> String {
    keys.join("+")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalises_aliases() {
        assert_eq!(parse_chord("Command+Shift+T").unwrap(), vec!["cmd", "shift", "t"]);
        assert_eq!(parse_chord("ctrl-c").unwrap(), vec!["ctrl", "c"]);
        assert_eq!(parse_chord("Return").unwrap(), vec!["enter"]);
        assert_eq!(parse_chord("shift+ctrl+tab").unwrap(), vec!["ctrl", "shift", "tab"]);
        assert_eq!(parse_chord("cmd+=").unwrap(), vec!["cmd", "="]);
        assert_eq!(parse_chord("cmd+-").unwrap(), vec!["cmd", "-"]);
        assert_eq!(parse_chord("F5").unwrap(), vec!["f5"]);
        assert_eq!(parse_chord("primary+t").unwrap(), vec!["primary", "t"]);
        assert_eq!(parse_chord("intro").unwrap(), vec!["enter"]);
    }

    #[test]
    fn rejects_garbage() {
        assert!(parse_chord("cmd+banana").is_err());
        assert!(parse_chord("cmd+shift").is_err());
        assert!(parse_chord("").is_err());
        assert!(parse_chord("f99").is_err());
    }
}
