//! The line-command grammar. One command per line; a line runs as soon as its
//! newline arrives, while the model is still writing the next one.
//!
//! ```text
//! move X Y                 click X Y ["label"] [left|right|middle] [xN]
//! double X Y ["label"]     drag X1 Y1 X2 Y2       scroll X Y DX DY
//! type "text"              press KEY[+KEY]        hold KEY | release KEY
//! hold mouse [button]      release mouse          wait MS
//! open "Safari" | open "https://example.com"     confirm "why this needs a yes"
//! say "short reply"        done "summary"         note "remember this"
//! point X Y ["label"]      circle X Y R           arrow X1 Y1 X2 Y2
//! highlight X Y W H        clear
//! press #N                 type #N "text"         focus #N
//! press [button "Send"]    type [textfield "To"] "text"
//! ```
//!
//! `#N` is a control in the element list the model was shown; `[role "name"]`
//! is the same control by name, which is how history and routines keep it.
//!
//! Coordinates are screenshot pixels. The parser is lenient with what models
//! actually write: bullets, numbering, backticks, code fences, `click(10, 20)`,
//! commas between numbers and smart quotes are all accepted. A line that does
//! not start with a known verb is prose and is ignored.

use crate::elements::ElementRef;
use crate::keys::{parse_chord, KeyError};
use serde::{Deserialize, Serialize};
use thiserror::Error;

pub const MAX_TYPE_CHARS: usize = 2_000;
pub const MAX_WAIT_MS: u64 = 10_000;
pub const MAX_LABEL_CHARS: usize = 120;
pub const MAX_OPEN_CHARS: usize = 300;
pub const MAX_COORD: i32 = 20_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum MouseButton {
    #[default]
    Left,
    Right,
    Middle,
}

impl MouseButton {
    fn parse(s: &str) -> Option<Self> {
        match s {
            "left" | "izquierdo" => Some(Self::Left),
            "right" | "derecho" => Some(Self::Right),
            "middle" | "central" => Some(Self::Middle),
            _ => None,
        }
    }
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Left => "left",
            Self::Right => "right",
            Self::Middle => "middle",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "verb", rename_all = "snake_case")]
pub enum Command {
    Move { x: i32, y: i32 },
    Click { x: i32, y: i32, button: MouseButton, count: u8, label: Option<String> },
    Drag { x1: i32, y1: i32, x2: i32, y2: i32 },
    Scroll { x: i32, y: i32, dx: i32, dy: i32 },
    Type { text: String },
    Press { keys: Vec<String> },
    Hold { key: String },
    Release { key: String },
    HoldMouse { button: MouseButton },
    ReleaseMouse,
    Wait { ms: u64 },
    Open { target: String },
    Confirm { reason: String },
    Say { text: String },
    Done { summary: String },
    Note { text: String },
    Point { x: i32, y: i32, label: Option<String> },
    Circle { x: i32, y: i32, r: i32 },
    Arrow { x1: i32, y1: i32, x2: i32, y2: i32 },
    Highlight { x: i32, y: i32, w: i32, h: i32 },
    Clear,
    ElPress { el: ElementRef },
    ElType { el: ElementRef, text: String },
    ElFocus { el: ElementRef },
}

impl Command {
    pub fn verb(&self) -> &'static str {
        match self {
            Command::Move { .. } => "move",
            Command::Click { count: 2, .. } => "double",
            Command::Click { .. } => "click",
            Command::Drag { .. } => "drag",
            Command::Scroll { .. } => "scroll",
            Command::Type { .. } => "type",
            Command::Press { .. } => "press",
            Command::Hold { .. } => "hold",
            Command::Release { .. } => "release",
            Command::HoldMouse { .. } => "hold mouse",
            Command::ReleaseMouse => "release mouse",
            Command::Wait { .. } => "wait",
            Command::Open { .. } => "open",
            Command::Confirm { .. } => "confirm",
            Command::Say { .. } => "say",
            Command::Done { .. } => "done",
            Command::Note { .. } => "note",
            Command::Point { .. } => "point",
            Command::Circle { .. } => "circle",
            Command::Arrow { .. } => "arrow",
            Command::Highlight { .. } => "highlight",
            Command::Clear => "clear",
            Command::ElPress { .. } => "press",
            Command::ElType { .. } => "type",
            Command::ElFocus { .. } => "focus",
        }
    }

    /// Changes the outside world (mouse, keyboard, launching things).
    pub fn is_mutating(&self) -> bool {
        matches!(
            self,
            Command::Click { .. }
                | Command::Drag { .. }
                | Command::Scroll { .. }
                | Command::Type { .. }
                | Command::Press { .. }
                | Command::Hold { .. }
                | Command::HoldMouse { .. }
                | Command::Open { .. }
                | Command::ElPress { .. }
                | Command::ElType { .. }
                | Command::ElFocus { .. }
        )
    }

    /// Only draws on the overlay: allowed in Guide mode.
    pub fn is_ink(&self) -> bool {
        matches!(self, Command::Point { .. } | Command::Circle { .. } | Command::Arrow { .. } | Command::Highlight { .. } | Command::Clear)
    }

    /// The screen point the command aims at, in screenshot pixels.
    pub fn target(&self) -> Option<(i32, i32)> {
        match *self {
            Command::Move { x, y }
            | Command::Click { x, y, .. }
            | Command::Scroll { x, y, .. }
            | Command::Point { x, y, .. }
            | Command::Circle { x, y, .. } => Some((x, y)),
            Command::Drag { x2, y2, .. } | Command::Arrow { x2, y2, .. } => Some((x2, y2)),
            Command::Highlight { x, y, w, h } => Some((x + w / 2, y + h / 2)),
            _ => None,
        }
    }

    /// The element the command acts on, for `press #N` and friends.
    pub fn element(&self) -> Option<&ElementRef> {
        match self {
            Command::ElPress { el } | Command::ElType { el, .. } | Command::ElFocus { el } => Some(el),
            _ => None,
        }
    }

    /// The label the model gave to what it acts on (`click 10 20 "Send"`).
    pub fn label(&self) -> Option<&str> {
        match self {
            Command::Click { label, .. } | Command::Point { label, .. } => label.as_deref(),
            _ => None,
        }
    }

    /// Canonical text of the command, the way the grammar writes it.
    pub fn to_line(&self) -> String {
        match self {
            Command::Move { x, y } => format!("move {x} {y}"),
            Command::Click { x, y, button, count, label } => {
                let mut s = if *count == 2 && *button == MouseButton::Left { format!("double {x} {y}") } else { format!("click {x} {y}") };
                if let Some(l) = label {
                    s.push(' ');
                    s.push_str(&quote(l));
                }
                if *button != MouseButton::Left {
                    s.push(' ');
                    s.push_str(button.as_str());
                }
                if *count > 1 && !(*count == 2 && *button == MouseButton::Left) {
                    s.push_str(&format!(" x{count}"));
                }
                s
            }
            Command::Drag { x1, y1, x2, y2 } => format!("drag {x1} {y1} {x2} {y2}"),
            Command::Scroll { x, y, dx, dy } => format!("scroll {x} {y} {dx} {dy}"),
            Command::Type { text } => format!("type {}", quote(text)),
            Command::Press { keys } => format!("press {}", keys.join("+")),
            Command::Hold { key } => format!("hold {key}"),
            Command::Release { key } => format!("release {key}"),
            Command::HoldMouse { button } => format!("hold mouse {}", button.as_str()),
            Command::ReleaseMouse => "release mouse".into(),
            Command::Wait { ms } => format!("wait {ms}"),
            Command::Open { target } => format!("open {}", quote(target)),
            Command::Confirm { reason } => format!("confirm {}", quote(reason)),
            Command::Say { text } => format!("say {}", quote(text)),
            Command::Done { summary } => format!("done {}", quote(summary)),
            Command::Note { text } => format!("note {}", quote(text)),
            Command::Point { x, y, label } => match label {
                Some(l) => format!("point {x} {y} {}", quote(l)),
                None => format!("point {x} {y}"),
            },
            Command::Circle { x, y, r } => format!("circle {x} {y} {r}"),
            Command::Arrow { x1, y1, x2, y2 } => format!("arrow {x1} {y1} {x2} {y2}"),
            Command::Highlight { x, y, w, h } => format!("highlight {x} {y} {w} {h}"),
            Command::Clear => "clear".into(),
            Command::ElPress { el } => format!("press {}", el.to_text()),
            Command::ElType { el, text } => format!("type {} {}", el.to_text(), quote(text)),
            Command::ElFocus { el } => format!("focus {}", el.to_text()),
        }
    }

    /// Scale the screenshot coordinates of this command (used for models that
    /// answer on a 0–1000 grid).
    pub fn map_coords(&mut self, f: impl Fn(i32, i32) -> (i32, i32)) {
        match self {
            Command::Move { x, y }
            | Command::Click { x, y, .. }
            | Command::Scroll { x, y, .. }
            | Command::Point { x, y, .. }
            | Command::Circle { x, y, .. } => {
                let (nx, ny) = f(*x, *y);
                *x = nx;
                *y = ny;
            }
            Command::Drag { x1, y1, x2, y2 } | Command::Arrow { x1, y1, x2, y2 } => {
                let (a, b) = f(*x1, *y1);
                let (c, d) = f(*x2, *y2);
                *x1 = a;
                *y1 = b;
                *x2 = c;
                *y2 = d;
            }
            Command::Highlight { x, y, w, h } => {
                let (a, b) = f(*x, *y);
                let (c, d) = f(*x + *w, *y + *h);
                *x = a;
                *y = b;
                *w = c - a;
                *h = d - b;
            }
            _ => {}
        }
    }
}

#[derive(Debug, Clone, Error, PartialEq, Eq)]
pub enum ParseError {
    #[error("`{verb}` needs {need}")]
    Args { verb: String, need: &'static str },
    #[error("number out of range in `{0}`")]
    Range(String),
    #[error(transparent)]
    Key(#[from] KeyError),
    #[error("text too long ({0} characters)")]
    TooLong(usize),
    #[error("unterminated quote")]
    Quote,
}

/// Double-quoted, with the escapes the tokenizer reads back.
pub fn quote(text: &str) -> String {
    let s = text.replace('\\', "\\\\").replace('"', "\\\"").replace('\n', "\\n").replace('\t', "\\t");
    format!("\"{s}\"")
}

#[derive(Debug, Clone, PartialEq)]
enum Tok {
    Word(String),
    Str(String),
}

impl Tok {
    fn text(&self) -> &str {
        match self {
            Tok::Word(s) | Tok::Str(s) => s,
        }
    }
}

fn tokenize(line: &str) -> Result<Vec<Tok>, ParseError> {
    let mut out = Vec::new();
    let mut chars = line.chars().peekable();
    while let Some(&c) = chars.peek() {
        if c.is_whitespace() || c == ',' {
            chars.next();
            continue;
        }
        if c == '"' {
            chars.next();
            let mut s = String::new();
            let mut closed = false;
            while let Some(c) = chars.next() {
                match c {
                    '\\' => match chars.next() {
                        Some('n') => s.push('\n'),
                        Some('t') => s.push('\t'),
                        Some(o) => s.push(o),
                        None => break,
                    },
                    '"' => {
                        closed = true;
                        break;
                    }
                    o => s.push(o),
                }
            }
            if !closed {
                return Err(ParseError::Quote);
            }
            out.push(Tok::Str(s));
            continue;
        }
        let mut w = String::new();
        while let Some(&c) = chars.peek() {
            if c.is_whitespace() || c == '"' || (c == ',' && !w.is_empty()) {
                break;
            }
            w.push(c);
            chars.next();
        }
        out.push(Tok::Word(w));
    }
    Ok(out)
}

/// Undo the habits of chat models: bullets, numbering, backticks, smart
/// quotes, `click(10, 20)`.
fn clean(line: &str) -> String {
    let mut s = line.trim().to_string();
    for (a, b) in [('“', '"'), ('”', '"'), ('„', '"'), ('«', '"'), ('»', '"'), ('‘', '\''), ('’', '\'')] {
        s = s.replace(a, &b.to_string());
    }
    let s = s.trim_matches('`').trim();
    let mut s = s.trim_start_matches(['-', '*', '•', '>']).trim_start().trim_matches('`').trim().to_string();
    // "1. click" / "2) click"
    let digits: String = s.chars().take_while(|c| c.is_ascii_digit()).collect();
    if !digits.is_empty() {
        let rest = &s[digits.len()..];
        if let Some(r) = rest.strip_prefix('.').or_else(|| rest.strip_prefix(')')) {
            s = r.trim_start().to_string();
        }
    }
    // click(10, 20) → click 10 20 ; only when the paren follows the verb.
    if let Some(open) = s.find('(') {
        let verb = &s[..open];
        if !verb.is_empty() && verb.chars().all(|c| c.is_ascii_alphabetic() || c == '_') && s.ends_with(')') {
            let inner = &s[open + 1..s.len() - 1];
            s = format!("{verb} {inner}");
        }
    }
    s.trim_end_matches(';').trim().to_string()
}

fn int(tok: Option<&Tok>, verb: &str, need: &'static str) -> Result<i32, ParseError> {
    let t = tok.ok_or_else(|| ParseError::Args { verb: verb.into(), need })?;
    let txt = t.text().trim_end_matches("px");
    let v: f64 = txt.parse().map_err(|_| ParseError::Args { verb: verb.into(), need })?;
    if !v.is_finite() || v.abs() > MAX_COORD as f64 {
        return Err(ParseError::Range(verb.into()));
    }
    Ok(v.round() as i32)
}

fn string_arg(toks: &[Tok], verb: &str, need: &'static str) -> Result<String, ParseError> {
    // Quoted string preferred; otherwise the rest of the line as words.
    let s = match toks.first() {
        Some(Tok::Str(s)) => s.clone(),
        Some(_) => toks.iter().map(Tok::text).collect::<Vec<_>>().join(" "),
        None => return Err(ParseError::Args { verb: verb.into(), need }),
    };
    if s.chars().count() > MAX_TYPE_CHARS {
        return Err(ParseError::TooLong(s.chars().count()));
    }
    Ok(s)
}

fn opt_label(toks: &[Tok]) -> Option<String> {
    toks.iter().find_map(|t| match t {
        Tok::Str(s) if !s.trim().is_empty() => Some(s.chars().take(MAX_LABEL_CHARS).collect()),
        _ => None,
    })
}

/// `#12` or `[button "Send"]` at the start of the arguments, and how many
/// tokens it took.
fn element_ref(toks: &[Tok]) -> Option<(ElementRef, usize)> {
    let Some(Tok::Word(w)) = toks.first() else { return None };
    if let Some(n) = w.strip_prefix('#') {
        return n.trim_end_matches(':').parse().ok().map(|n| (ElementRef::Id(n), 1));
    }
    let role = w.strip_prefix('[')?;
    match (toks.get(1), toks.get(2)) {
        (Some(Tok::Str(name)), Some(Tok::Word(close))) if close == "]" => {
            Some((ElementRef::Named { role: role.to_lowercase(), name: name.clone() }, 3))
        }
        _ => None,
    }
}

const VERBS: &[&str] = &[
    "focus",
    "move",
    "click",
    "double",
    "drag",
    "scroll",
    "type",
    "press",
    "hold",
    "release",
    "wait",
    "open",
    "confirm",
    "say",
    "done",
    "note",
    "point",
    "circle",
    "arrow",
    "highlight",
    "clear",
];

fn alias(v: &str) -> &str {
    match v {
        "doubleclick" | "double_click" | "dblclick" => "double",
        "rightclick" | "right_click" => "rightclick",
        "mouse_move" | "hover" | "moveto" | "move_to" => "move",
        "key" | "hotkey" | "keypress" | "key_press" => "press",
        "sleep" | "pause" => "wait",
        "finish" | "finished" | "complete" => "done",
        "write" | "type_text" => "type",
        "launch" | "goto" | "navigate" => "open",
        "ask" => "confirm",
        o => o,
    }
}

/// Parse one line. `Ok(None)` means prose (not a command).
pub fn parse_line(line: &str) -> Result<Option<Command>, ParseError> {
    let cleaned = clean(line);
    if cleaned.is_empty() || cleaned.starts_with("```") || cleaned.starts_with('#') {
        return Ok(None);
    }
    let toks = tokenize(&cleaned)?;
    let Some(first) = toks.first() else { return Ok(None) };
    let Tok::Word(verb_raw) = first else { return Ok(None) };
    let lower = verb_raw.to_lowercase();
    let verb = alias(lower.trim_end_matches(':'));
    if !VERBS.contains(&verb) && verb != "rightclick" {
        return Ok(None);
    }
    let rest = &toks[1..];
    if let Some((el, used)) = element_ref(rest) {
        match verb {
            "press" | "click" => return Ok(Some(Command::ElPress { el })),
            "focus" => return Ok(Some(Command::ElFocus { el })),
            "type" => return Ok(Some(Command::ElType { el, text: string_arg(&rest[used..], verb, "#N \"text\"")? })),
            _ => return Err(ParseError::Args { verb: verb.into(), need: "coordinates, not an element" }),
        }
    }
    let cmd = match verb {
        "focus" => return Err(ParseError::Args { verb: verb.into(), need: "#N" }),
        "move" => Command::Move { x: int(rest.first(), verb, "X Y")?, y: int(rest.get(1), verb, "X Y")? },
        "click" | "double" | "rightclick" => {
            let x = int(rest.first(), verb, "X Y")?;
            let y = int(rest.get(1), verb, "X Y")?;
            let mut button = if verb == "rightclick" { MouseButton::Right } else { MouseButton::Left };
            let mut count = if verb == "double" { 2 } else { 1 };
            for t in rest.iter().skip(2) {
                if let Tok::Word(w) = t {
                    let w = w.to_lowercase();
                    if let Some(b) = MouseButton::parse(&w) {
                        button = b;
                    } else if let Some(n) = w.strip_prefix('x').and_then(|n| n.parse::<u8>().ok()) {
                        count = n.clamp(1, 3);
                    }
                }
            }
            Command::Click { x, y, button, count, label: opt_label(&rest[2.min(rest.len())..]) }
        }
        "drag" | "arrow" => {
            let need = "X1 Y1 X2 Y2";
            let (x1, y1, x2, y2) = (
                int(rest.first(), verb, need)?,
                int(rest.get(1), verb, need)?,
                int(rest.get(2), verb, need)?,
                int(rest.get(3), verb, need)?,
            );
            if verb == "drag" {
                Command::Drag { x1, y1, x2, y2 }
            } else {
                Command::Arrow { x1, y1, x2, y2 }
            }
        }
        "scroll" => {
            // Also accept `scroll down` / `scroll up 5` without coordinates.
            if let Some(Tok::Word(dir)) = rest.first() {
                let d = dir.to_lowercase();
                if d == "up" || d == "down" {
                    let n = rest.get(1).and_then(|t| t.text().parse::<i32>().ok()).unwrap_or(3).clamp(1, 30);
                    let dy = if d == "down" { n * 120 } else { -n * 120 };
                    // -1 means "at the pointer / screen centre", filled in by the brain.
                    return Ok(Some(Command::Scroll { x: -1, y: -1, dx: 0, dy }));
                }
            }
            let need = "X Y DX DY";
            Command::Scroll {
                x: int(rest.first(), verb, need)?,
                y: int(rest.get(1), verb, need)?,
                dx: int(rest.get(2), verb, need)?,
                dy: int(rest.get(3), verb, need)?,
            }
        }
        "type" => Command::Type { text: string_arg(rest, verb, "\"text\"")? },
        "press" => {
            let chord = rest.iter().map(Tok::text).collect::<Vec<_>>().join("");
            if chord.is_empty() {
                return Err(ParseError::Args { verb: verb.into(), need: "KEY[+KEY]" });
            }
            Command::Press { keys: parse_chord(&chord)? }
        }
        "hold" | "release" => {
            let what = rest.first().map(|t| t.text().to_lowercase()).unwrap_or_default();
            if what == "mouse" || what == "button" {
                if verb == "hold" {
                    let button = rest.get(1).and_then(|t| MouseButton::parse(&t.text().to_lowercase())).unwrap_or_default();
                    Command::HoldMouse { button }
                } else {
                    Command::ReleaseMouse
                }
            } else {
                let keys = parse_chord(&what)?;
                let key = keys.last().cloned().ok_or(ParseError::Args { verb: verb.into(), need: "KEY" })?;
                if verb == "hold" {
                    Command::Hold { key }
                } else {
                    Command::Release { key }
                }
            }
        }
        "wait" => {
            let t = rest.first().ok_or(ParseError::Args { verb: verb.into(), need: "MS" })?;
            let txt = t.text().to_lowercase();
            let ms = if let Some(s) = txt.strip_suffix("ms") {
                s.parse::<f64>().ok()
            } else if let Some(s) = txt.strip_suffix('s') {
                s.parse::<f64>().ok().map(|v| v * 1000.0)
            } else {
                txt.parse::<f64>().ok()
            }
            .ok_or(ParseError::Args { verb: verb.into(), need: "MS" })?;
            Command::Wait { ms: (ms.max(0.0) as u64).min(MAX_WAIT_MS) }
        }
        "open" => {
            let target = string_arg(rest, verb, "\"app, folder or URL\"")?;
            if target.chars().count() > MAX_OPEN_CHARS {
                return Err(ParseError::TooLong(target.chars().count()));
            }
            Command::Open { target: target.trim().to_string() }
        }
        "confirm" => Command::Confirm { reason: string_arg(rest, verb, "\"reason\"")? },
        "say" => Command::Say { text: string_arg(rest, verb, "\"text\"")? },
        "done" => Command::Done { summary: if rest.is_empty() { String::new() } else { string_arg(rest, verb, "\"summary\"")? } },
        "note" => Command::Note { text: string_arg(rest, verb, "\"text\"")? },
        "point" => Command::Point {
            x: int(rest.first(), verb, "X Y")?,
            y: int(rest.get(1), verb, "X Y")?,
            label: opt_label(&rest[2.min(rest.len())..]),
        },
        "circle" => Command::Circle {
            x: int(rest.first(), verb, "X Y R")?,
            y: int(rest.get(1), verb, "X Y R")?,
            r: int(rest.get(2), verb, "X Y R")?.abs(),
        },
        "highlight" => Command::Highlight {
            x: int(rest.first(), verb, "X Y W H")?,
            y: int(rest.get(1), verb, "X Y W H")?,
            w: int(rest.get(2), verb, "X Y W H")?.abs(),
            h: int(rest.get(3), verb, "X Y W H")?.abs(),
        },
        "clear" => Command::Clear,
        _ => return Ok(None),
    };
    Ok(Some(cmd))
}

/// A parsed line with its source text.
#[derive(Debug, Clone, PartialEq)]
pub struct Line {
    pub raw: String,
    pub result: Result<Command, ParseError>,
}

/// Incremental parser: feed streamed text, get complete lines as soon as
/// their newline arrives.
#[derive(Debug, Default)]
pub struct LineParser {
    buf: String,
    in_fence: bool,
    pub prose: Vec<String>,
}

impl LineParser {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn push(&mut self, chunk: &str) -> Vec<Line> {
        self.buf.push_str(chunk);
        let mut out = Vec::new();
        while let Some(i) = self.buf.find('\n') {
            let line: String = self.buf.drain(..=i).collect();
            if let Some(l) = self.take(line.trim_end_matches(['\n', '\r'])) {
                out.push(l);
            }
        }
        out
    }

    pub fn finish(&mut self) -> Vec<Line> {
        let rest = std::mem::take(&mut self.buf);
        self.take(rest.trim()).into_iter().collect()
    }

    fn take(&mut self, line: &str) -> Option<Line> {
        let t = line.trim();
        if t.starts_with("```") {
            self.in_fence = !self.in_fence;
            return None;
        }
        if t.is_empty() {
            return None;
        }
        match parse_line(t) {
            Ok(None) => {
                self.prose.push(t.to_string());
                None
            }
            Ok(Some(c)) => Some(Line { raw: t.to_string(), result: Ok(c) }),
            Err(e) => Some(Line { raw: t.to_string(), result: Err(e) }),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(s: &str) -> Command {
        parse_line(s).unwrap().unwrap()
    }

    #[test]
    fn basic_verbs() {
        assert_eq!(p("move 10 20"), Command::Move { x: 10, y: 20 });
        assert_eq!(p("click 5 6"), Command::Click { x: 5, y: 6, button: MouseButton::Left, count: 1, label: None });
        assert_eq!(
            p("click 5 6 \"Send\" right x2"),
            Command::Click { x: 5, y: 6, button: MouseButton::Right, count: 2, label: Some("Send".into()) }
        );
        assert_eq!(p("double 1 2").verb(), "double");
        assert_eq!(p("type \"hola \\\"mundo\\\"\""), Command::Type { text: "hola \"mundo\"".into() });
        assert_eq!(p("press cmd+shift+t"), Command::Press { keys: vec!["cmd".into(), "shift".into(), "t".into()] });
        assert_eq!(p("wait 2s"), Command::Wait { ms: 2000 });
        assert_eq!(p("wait 99999"), Command::Wait { ms: MAX_WAIT_MS });
        assert_eq!(p("open \"Safari\""), Command::Open { target: "Safari".into() });
        assert_eq!(p("hold mouse"), Command::HoldMouse { button: MouseButton::Left });
        assert_eq!(p("release mouse"), Command::ReleaseMouse);
        assert_eq!(p("done"), Command::Done { summary: String::new() });
        assert_eq!(p("scroll down 2"), Command::Scroll { x: -1, y: -1, dx: 0, dy: 240 });
    }

    #[test]
    fn lenient_with_models() {
        assert_eq!(p("- `click(10, 20)`"), p("click 10 20"));
        assert_eq!(p("1. move 3, 4"), Command::Move { x: 3, y: 4 });
        assert_eq!(p("type “smart quotes”"), Command::Type { text: "smart quotes".into() });
        assert_eq!(p("hotkey ctrl+c"), Command::Press { keys: vec!["ctrl".into(), "c".into()] });
        assert_eq!(p("Click 10.4 19.6").target(), Some((10, 20)));
    }

    #[test]
    fn prose_is_ignored() {
        assert_eq!(parse_line("I will now click the button").unwrap(), None);
        assert_eq!(parse_line("").unwrap(), None);
        assert_eq!(parse_line("# comment").unwrap(), None);
    }

    #[test]
    fn errors() {
        assert!(parse_line("click 10").is_err());
        assert!(parse_line("press cmd+nope").is_err());
        assert!(parse_line("type \"open").is_err());
        assert!(parse_line("move 1 99999999").is_err());
    }

    #[test]
    fn roundtrip() {
        for s in [
            "click 1 2 \"Send\"",
            "double 3 4",
            "click 5 6 right",
            "type \"a\\nb\"",
            "press ctrl+shift+tab",
            "scroll 10 10 0 -240",
            "point 4 5 \"here\"",
            "highlight 1 2 3 4",
        ] {
            assert_eq!(p(&p(s).to_line()), p(s), "{s}");
        }
    }

    #[test]
    fn streaming() {
        let mut lp = LineParser::new();
        assert!(lp.push("Sure, here we go:\ncli").is_empty());
        let l = lp.push("ck 1 2\ntype \"x\"");
        assert_eq!(l.len(), 1);
        assert_eq!(l[0].raw, "click 1 2");
        let l = lp.finish();
        assert_eq!(l[0].result, Ok(Command::Type { text: "x".into() }));
        assert_eq!(lp.prose, vec!["Sure, here we go:"]);
    }

    #[test]
    fn elements() {
        assert_eq!(p("press #12"), Command::ElPress { el: ElementRef::Id(12) });
        assert_eq!(p("click #12"), p("press #12"));
        assert_eq!(p("type #3 \"hola\""), Command::ElType { el: ElementRef::Id(3), text: "hola".into() });
        let named = "type [textfield \"To: \\\"all\\\"\"] \"hi\"";
        assert_eq!(p(named).to_line(), named);
        assert_eq!(p("press [button \"Send\"]").verb(), "press");
        assert_eq!(p("focus #4").element(), Some(&ElementRef::Id(4)));
        assert!(parse_line("focus").is_err());
        assert!(parse_line("drag #4 #5").is_err());
        assert_eq!(p("press ctrl+c").element(), None);
    }

    #[test]
    fn grid_mapping() {
        let mut c = p("drag 0 0 1000 1000");
        c.map_coords(|x, y| (x * 2, y / 2));
        assert_eq!(c, Command::Drag { x1: 0, y1: 0, x2: 2000, y2: 500 });
    }
}
