//! Secret scrubbing. Applied to everything AstroPilot writes to logs and to
//! provider error messages, and used by the gate to notice secrets being typed.

use regex::Regex;
use std::sync::LazyLock;

static PATTERNS: LazyLock<Vec<Regex>> = LazyLock::new(|| {
    [
        r"sk-ant-[A-Za-z0-9_\-]{16,}",
        r"sk-(?:proj-|or-v1-|live_|test_)?[A-Za-z0-9_\-]{20,}",
        r"gh[pousr]_[A-Za-z0-9]{30,}",
        r"github_pat_[A-Za-z0-9_]{40,}",
        r"AKIA[0-9A-Z]{16}",
        r"AIza[0-9A-Za-z_\-]{35}",
        r"xox[baprs]-[A-Za-z0-9\-]{10,}",
        r"gsk_[A-Za-z0-9]{40,}",
        r"eyJ[A-Za-z0-9_\-]{10,}\.[A-Za-z0-9_\-]{10,}\.[A-Za-z0-9_\-]{10,}",
        r"(?i)bearer\s+[A-Za-z0-9._\-]{16,}",
        r"(?i)(?:api[_-]?key|token|secret|password|contrase(?:ñ|n)a)\s*[:=]\s*\S{6,}",
        r"-----BEGIN [A-Z ]*PRIVATE KEY-----",
    ]
    .iter()
    .map(|p| Regex::new(p).unwrap())
    .collect()
});

static CARD: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\b(?:\d[ -]?){13,19}\b").unwrap());
static IBAN: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\b[A-Z]{2}\d{2}(?:[ ]?[A-Z0-9]{4}){3,7}(?:[ ]?[A-Z0-9]{1,4})?\b").unwrap());

fn luhn(digits: &str) -> bool {
    let ds: Vec<u32> = digits.chars().filter_map(|c| c.to_digit(10)).collect();
    if !(13..=19).contains(&ds.len()) {
        return false;
    }
    let sum: u32 = ds
        .iter()
        .rev()
        .enumerate()
        .map(|(i, &d)| {
            if i % 2 == 1 {
                let x = d * 2;
                if x > 9 {
                    x - 9
                } else {
                    x
                }
            } else {
                d
            }
        })
        .sum();
    sum.is_multiple_of(10)
}

fn iban_ok(s: &str) -> bool {
    let compact: String = s.chars().filter(|c| !c.is_whitespace()).collect();
    if compact.len() < 15 || compact.len() > 34 {
        return false;
    }
    let (head, tail) = compact.split_at(4);
    let rearranged = format!("{tail}{head}");
    let mut rem: u64 = 0;
    for c in rearranged.chars() {
        let v = if c.is_ascii_digit() {
            c.to_digit(10).unwrap() as u64
        } else if c.is_ascii_uppercase() {
            c as u64 - 'A' as u64 + 10
        } else {
            return false;
        };
        let width = if v >= 10 { 100 } else { 10 };
        rem = (rem * width + v) % 97;
    }
    rem == 1
}

/// Replace secrets, card numbers and IBANs with `[redacted]`, plus any of
/// the `extra` literal values (the user's own keys).
pub fn redact(text: &str, extra: &[&str]) -> String {
    let mut out = text.to_string();
    for v in extra {
        if v.len() >= 8 {
            out = out.replace(v, "[redacted]");
        }
    }
    for re in PATTERNS.iter() {
        out = re.replace_all(&out, "[redacted]").into_owned();
    }
    out = CARD.replace_all(&out, |c: &regex::Captures| if luhn(&c[0]) { "[card]".to_string() } else { c[0].to_string() }).into_owned();
    out = IBAN.replace_all(&out, |c: &regex::Captures| if iban_ok(&c[0]) { "[iban]".to_string() } else { c[0].to_string() }).into_owned();
    out
}

/// True when the text contains something that looks like a secret.
pub fn looks_secret(text: &str) -> bool {
    redact(text, &[]) != text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scrubs() {
        assert_eq!(redact("key sk-proj-abcdefghijklmnopqrstuvwx1234 ok", &[]), "key [redacted] ok");
        assert_eq!(redact("Authorization: Bearer abcdefghijklmnopqrstuvwxyz", &[]), "Authorization: [redacted]");
        assert_eq!(redact("card 4111 1111 1111 1111", &[]), "card [card]");
        assert_eq!(redact("not a card 1234 5678 9012 3456", &[]), "not a card 1234 5678 9012 3456");
        assert_eq!(redact("IBAN ES91 2100 0418 4502 0005 1332", &[]), "IBAN [iban]");
        assert_eq!(redact("my-own-key-value!", &["my-own-key-value"]), "[redacted]!");
        assert!(!looks_secret("hello world"));
        assert!(looks_secret("contraseña: hunter22"));
    }
}
