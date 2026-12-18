//! Instant commands: a small English **and Spanish** grammar matched before any
//! model call. A match becomes ordinary command lines that go through the same
//! safety gate and mode as anything a model writes, in about a millisecond,
//! with no key and no network.
//!
//! | English                         | Español                                  | Runs                       |
//! |---------------------------------|------------------------------------------|----------------------------|
//! | scroll down / up [N], a bit     | baja / sube [N], un poco, desplázate…   | `scroll X Y 0 DY`          |
//! | page down, scroll down a page   | página abajo, baja una página            | `scroll` 85 % of the frame |
//! | next tab / previous tab         | siguiente pestaña / pestaña anterior     | `press ctrl+tab`…          |
//! | zoom in / zoom out              | acerca / aleja, amplía / reduce          | `press primary+=` / `-`    |
//! | go back, reload, new tab, find  | atrás, recarga, nueva pestaña, buscar    | browser shortcut           |
//! | undo, redo, copy, paste, select all | deshacer, rehacer, copiar, pegar, seleccionar todo | shortcut   |
//! | press cmd+t                     | pulsa ctrl+t                             | `press …`                  |
//! | click, double click, right click | clic, doble clic, clic derecho          | at the pointer             |
//! | type hello                      | escribe hola                             | `type "…"`                 |
//! | open Safari / open github.com   | abre Safari / abre github.com            | `open "…"`                 |
//! | again, a little more            | otra vez, un poco más                    | repeats the last scroll    |
//!
//! Anything that reads like a task ("open Mail and write to Ana", "abre Mail y
//! escribe a Ana") is *not* matched and goes to the model.

use crate::grammar::{quote, MAX_TYPE_CHARS};
use crate::keys::parse_chord;
use crate::platform::Platform;
use regex::Regex;
use std::sync::LazyLock;
use std::time::{Duration, Instant};
use unicode_normalization::UnicodeNormalization;

pub const REPEAT_WINDOW: Duration = Duration::from_secs(15);
pub const NOTCH_PX: i32 = 120;
pub const DEFAULT_NOTCHES: i32 = 3;
pub const MAX_NOTCHES: i32 = 30;
pub const PAGE_FRACTION: f64 = 0.85;

/// What the matcher needs to know about the moment.
#[derive(Debug, Clone)]
pub struct InstantContext {
    pub frame_w: i32,
    pub frame_h: i32,
    /// Pointer in screenshot pixels, when known.
    pub pointer: Option<(i32, i32)>,
    pub platform: Platform,
    /// Name of the app in front, lowercased, when known.
    pub app: Option<String>,
    pub last_scroll: Option<(Instant, i32)>,
}

impl InstantContext {
    pub fn new(frame_w: i32, frame_h: i32, platform: Platform) -> Self {
        Self { frame_w, frame_h, pointer: None, platform, app: None, last_scroll: None }
    }
    fn at(&self) -> (i32, i32) {
        self.pointer.unwrap_or((self.frame_w / 2, self.frame_h / 2))
    }
    fn is_browser(&self) -> bool {
        match &self.app {
            None => true, // unknown app: browser shortcuts are the common case
            Some(a) => BROWSERS.iter().any(|b| a.contains(b)),
        }
    }
}

const BROWSERS: &[&str] = &[
    "safari",
    "chrome",
    "chromium",
    "firefox",
    "edge",
    "msedge",
    "brave",
    "arc",
    "opera",
    "vivaldi",
    "orion",
    "zen",
    "librewolf",
    "waterfox",
    "floorp",
    "tor browser",
    "duckduckgo",
    "epiphany",
];

#[derive(Debug, Clone, PartialEq)]
pub struct InstantMatch {
    /// Command lines in the grammar, ready for the gate.
    pub lines: Vec<String>,
    /// What was understood, for the UI ("scroll down" / "bajar").
    pub kind: &'static str,
    /// Scroll amount to remember for "again" / "otra vez".
    pub scroll_dy: Option<i32>,
}

/// Lowercase, strip accents, collapse spaces, drop polite words and final punctuation.
pub fn normalize(text: &str) -> String {
    let lower: String = text.trim().to_lowercase().nfd().filter(|c| !is_mark(*c)).collect();
    let mut s = SPACES.replace_all(&lower, " ").trim().to_string();
    loop {
        let before = s.clone();
        s = POLITE_PREFIX.replace(&s, "").trim().to_string();
        s = POLITE_SUFFIX.replace(&s, "").trim().to_string();
        s = s.trim_end_matches(['.', '!', '?', '¡', '¿']).trim().to_string();
        s = s.trim_start_matches(['¡', '¿']).trim().to_string();
        if s == before {
            break;
        }
    }
    s
}

fn is_mark(c: char) -> bool {
    matches!(c as u32, 0x0300..=0x036F)
}

static SPACES: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\s+").unwrap());
static POLITE_PREFIX: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"^(?:please|por favor|hey astropilot|oye astropilot|astropilot|pilot|can you|could you|would you|puedes|podrias|quiero que)[,\s]+",
    )
    .unwrap()
});
static POLITE_SUFFIX: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[,\s]+(?:please|por favor|thanks|gracias)$").unwrap());

/// Words that make a phrase a task for the model.
static TASKY: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"\b(and|then|in|into|on|onto|to|with|for|from|at|about|after|before|until|so|that|which|if|y|e|luego|despues|en|con|para|desde|hasta|que|si|cuando|antes|entonces)\b|[,;:]",
    )
    .unwrap()
});
static ARTICLE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^(a|an|the|my|some|this|that|un|una|unos|unas|el|la|los|las|mi|mis|algo|este|esta|ese|esa)\b").unwrap());

static SCROLL_EN: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^scroll (up|down)(?: (?:by )?(\d{1,2})(?: (?:times|notches|steps|lines))?| (a (?:little )?bit|a little|a lot|more))?$")
        .unwrap()
});
static SCROLL_ES: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^(?:(baja|bajar|sube|subir)|(?:desplazate|desplazar|desplaza|scroll|haz scroll|ve) (?:hacia )?(abajo|arriba))(?: (\d{1,2})(?: veces)?| (un poco|un poquito|mucho|mas))?$").unwrap()
});
static PAGE_EN: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"^(?:page (up|down)|(?:scroll|go|move) (up|down) (?:by )?(?:(half) (?:a )?|(a|one|two|three|\d) (?:full )?)(?:page|screen)s?)$",
    )
    .unwrap()
});
static PAGE_ES: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^(?:pagina (abajo|arriba)|(?:baja|sube|bajar|subir) (?:(media) pagina|(una|dos|tres|\d) paginas?))$").unwrap()
});
static TAB: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^(?:(?:go|switch) to )?(?:the )?(next|previous|prev) tab$|^(?:ve a |cambia a )?(?:la )?(siguiente|proxima) pestana$|^(?:ve a |cambia a )?(?:la )?pestana (anterior|siguiente)$").unwrap()
});
static ZOOM: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^(?:zoom (in|out)|(acerca|amplia|aumenta|agranda)(?: el zoom)?|(aleja|reduce|disminuye|achica)(?: el zoom)?|haz zoom)$")
        .unwrap()
});
static CLICK: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^(?:(double|right)[\s-]?click(?: (?:here|there|it|that))?|click(?: (?:here|there|it|that))?|(?:haz )?(doble )?clic(?:k)?(?: (derecho))?(?: aqui| ahi)?|pulsa aqui|clica(?: aqui)?)$").unwrap()
});
static PRESS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(?:press|hit|pulsa|presiona|aprieta|teclea la tecla) (.+)$").unwrap());
static TYPE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(?:type|write|escribe|teclea) (.+)$").unwrap());
static OPEN: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^(?:open|launch|start|abre|abrir|lanza|inicia|ejecuta) (?:the |el |la )?(.+)$").unwrap());
static AGAIN: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^(?:(again|once more|otra vez|de nuevo|repite|mas)|(a (?:little|bit) more|un poco mas))$").unwrap());
static OPEN_NAME: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[\w .'&+~/:@?=%#-]+$").unwrap());

/// Shortcut phrases → (kind, chord template, browser only).
fn shortcut(s: &str) -> Option<(&'static str, &'static str, bool)> {
    let table: &[(&str, &str, bool, &[&str])] = &[
        (
            "find",
            "primary+f",
            true,
            &[
                "find",
                "find on this page",
                "find on page",
                "search this page",
                "buscar en la pagina",
                "buscar en esta pagina",
                "abre la barra de busqueda",
                "busca en la pagina",
            ],
        ),
        (
            "back",
            "back",
            true,
            &["back", "go back", "atras", "ir atras", "vuelve atras", "volver", "volver atras", "regresar", "pagina anterior"],
        ),
        ("forward", "forward", true, &["go forward", "adelante", "ir adelante", "avanzar", "pagina siguiente"]),
        (
            "reload",
            "primary+r",
            true,
            &[
                "reload",
                "refresh",
                "reload the page",
                "refresh the page",
                "reload this page",
                "refresh this page",
                "recarga",
                "recargar",
                "recarga la pagina",
                "actualiza la pagina",
                "actualizar",
                "refresca",
            ],
        ),
        (
            "new_tab",
            "primary+t",
            true,
            &[
                "new tab",
                "open a new tab",
                "open new tab",
                "nueva pestana",
                "abre una nueva pestana",
                "abre una pestana nueva",
                "pestana nueva",
            ],
        ),
        (
            "close_tab",
            "primary+w",
            true,
            &["close tab", "close this tab", "close the tab", "cierra la pestana", "cierra esta pestana", "cerrar pestana"],
        ),
        ("undo", "primary+z", false, &["undo", "undo that", "undo it", "deshacer", "deshaz", "deshaz eso", "deshacer eso"]),
        ("redo", "redo", false, &["redo", "rehacer", "rehaz"]),
        ("copy", "primary+c", false, &["copy", "copy that", "copy it", "copiar", "copia", "copia eso"]),
        ("paste", "primary+v", false, &["paste", "paste it", "pegar", "pega", "pegalo", "pega eso"]),
        ("cut", "primary+x", false, &["cut", "cut that", "cortar", "corta", "corta eso"]),
        ("select_all", "primary+a", false, &["select all", "select everything", "seleccionar todo", "selecciona todo"]),
        ("save", "primary+s", false, &["save", "save it", "save this", "guardar", "guarda", "guardalo", "guarda esto"]),
    ];
    table.iter().find(|(_, _, _, phrases)| phrases.contains(&s)).map(|(k, c, b, _)| (*k, *c, *b))
}

fn word_num(w: &str) -> Option<i32> {
    match w {
        "a" | "one" | "una" | "un" | "1" => Some(1),
        "two" | "dos" => Some(2),
        "three" | "tres" => Some(3),
        "four" | "cuatro" => Some(4),
        "five" | "cinco" => Some(5),
        n => n.parse().ok(),
    }
}

/// Try to match `text`. `None` means: ask the model.
pub fn match_instant(text: &str, ctx: &InstantContext) -> Option<InstantMatch> {
    let raw_trimmed = text.trim();
    let s = normalize(text);
    if s.is_empty() || s.len() > 200 {
        return None;
    }
    let (px, py) = ctx.at();
    let page = ((ctx.frame_h as f64) * PAGE_FRACTION).round() as i32;
    let scroll = |dy: i32, kind: &'static str| InstantMatch { lines: vec![format!("scroll {px} {py} 0 {dy}")], kind, scroll_dy: Some(dy) };

    // Scrolling, English.
    if let Some(c) = SCROLL_EN.captures(&s) {
        let down = &c[1] == "down";
        let notches = if let Some(n) = c.get(2) {
            n.as_str().parse::<i32>().ok()?.clamp(1, MAX_NOTCHES)
        } else if let Some(q) = c.get(3) {
            match q.as_str() {
                "a lot" => 10,
                "more" => DEFAULT_NOTCHES,
                _ => 1,
            }
        } else {
            DEFAULT_NOTCHES
        };
        let dy = notches * NOTCH_PX * if down { 1 } else { -1 };
        return Some(scroll(dy, if down { "scroll_down" } else { "scroll_up" }));
    }
    // Scrolling, Spanish.
    if let Some(c) = SCROLL_ES.captures(&s) {
        let dir = c.get(1).or(c.get(2)).map(|m| m.as_str()).unwrap_or("");
        let down = matches!(dir, "baja" | "bajar" | "abajo");
        let notches = if let Some(n) = c.get(3) {
            n.as_str().parse::<i32>().ok()?.clamp(1, MAX_NOTCHES)
        } else if let Some(q) = c.get(4) {
            match q.as_str() {
                "mucho" => 10,
                "mas" => DEFAULT_NOTCHES,
                _ => 1,
            }
        } else {
            DEFAULT_NOTCHES
        };
        let dy = notches * NOTCH_PX * if down { 1 } else { -1 };
        return Some(scroll(dy, if down { "scroll_down" } else { "scroll_up" }));
    }
    // Pages.
    if let Some(c) = PAGE_EN.captures(&s) {
        let dir = c.get(1).or(c.get(2)).map(|m| m.as_str()).unwrap_or("down");
        let pages = if c.get(3).is_some() { 0.5 } else { c.get(4).and_then(|m| word_num(m.as_str())).unwrap_or(1).clamp(1, 10) as f64 };
        let dy = ((page as f64) * pages).round() as i32 * if dir == "down" { 1 } else { -1 };
        return Some(scroll(dy, "page"));
    }
    if let Some(c) = PAGE_ES.captures(&s) {
        let down = s.contains("abajo") || s.starts_with("baja");
        let pages = if c.get(2).is_some() { 0.5 } else { c.get(3).and_then(|m| word_num(m.as_str())).unwrap_or(1).clamp(1, 10) as f64 };
        let dy = ((page as f64) * pages).round() as i32 * if down { 1 } else { -1 };
        return Some(scroll(dy, "page"));
    }
    // Again / a little more.
    if let Some(c) = AGAIN.captures(&s) {
        let (at, dy) = ctx.last_scroll?;
        if at.elapsed() > REPEAT_WINDOW {
            return None;
        }
        let dy = if c.get(2).is_some() { dy / 2 } else { dy };
        return Some(scroll(dy, "again"));
    }
    // Tabs.
    if let Some(c) = TAB.captures(&s) {
        let next = matches!(c.get(1).or(c.get(2)).or(c.get(3)).map(|m| m.as_str()), Some("next" | "siguiente" | "proxima"));
        let chord = if next { "ctrl+tab" } else { "ctrl+shift+tab" };
        return Some(InstantMatch { lines: vec![format!("press {chord}")], kind: "tab", scroll_dy: None });
    }
    // Zoom.
    if let Some(c) = ZOOM.captures(&s) {
        let zin = c.get(1).map(|m| m.as_str() == "in").unwrap_or(false) || c.get(2).is_some() || s == "haz zoom";
        let chord = ctx.platform.resolve_chord(if zin { "primary+=" } else { "primary+-" });
        return Some(InstantMatch { lines: vec![format!("press {chord}")], kind: "zoom", scroll_dy: None });
    }
    // Shortcuts.
    if let Some((kind, chord, browser_only)) = shortcut(&s) {
        if browser_only && !ctx.is_browser() {
            return None;
        }
        let chord = match (chord, ctx.platform) {
            ("back", Platform::Mac) => "cmd+[".to_string(),
            ("back", _) => "alt+left".to_string(),
            ("forward", Platform::Mac) => "cmd+]".to_string(),
            ("forward", _) => "alt+right".to_string(),
            ("redo", Platform::Mac) => "cmd+shift+z".to_string(),
            ("redo", _) => "ctrl+y".to_string(),
            (c, p) => p.resolve_chord(c),
        };
        return Some(InstantMatch { lines: vec![format!("press {chord}")], kind, scroll_dy: None });
    }
    // Clicks at the pointer.
    if let Some(c) = CLICK.captures(&s) {
        let double = c.get(1).map(|m| m.as_str() == "double").unwrap_or(false) || c.get(2).is_some();
        let right = c.get(1).map(|m| m.as_str() == "right").unwrap_or(false) || c.get(3).is_some();
        let line = if double {
            format!("double {px} {py}")
        } else if right {
            format!("click {px} {py} right")
        } else {
            format!("click {px} {py}")
        };
        return Some(InstantMatch { lines: vec![line], kind: "click", scroll_dy: None });
    }
    // press <chord>
    if let Some(c) = PRESS.captures(&s) {
        let chord_txt = c[1].replace(" plus ", "+").replace(" mas ", "+").replace(' ', "+");
        let keys = parse_chord(&chord_txt).ok()?;
        let chord = ctx.platform.resolve_chord(&keys.join("+"));
        return Some(InstantMatch { lines: vec![format!("press {chord}")], kind: "press", scroll_dy: None });
    }
    // type <text>: keep the user's original casing and accents.
    if TYPE.is_match(&s) {
        let original = strip_verb(raw_trimmed, &["type", "write", "escribe", "teclea"])?;
        let quoted = original.starts_with('"') && original.ends_with('"') && original.len() >= 2;
        let body = if quoted { &original[1..original.len() - 1] } else { original };
        if body.is_empty() || body.chars().count() > MAX_TYPE_CHARS {
            return None;
        }
        if !quoted {
            let n = normalize(body);
            if ARTICLE.is_match(&n) || TASKY.is_match(&n) {
                return None; // "type a reply to Anna" is a task
            }
        }
        return Some(InstantMatch { lines: vec![format!("type {}", quote(body))], kind: "type", scroll_dy: None });
    }
    // open <name or url>
    if let Some(c) = OPEN.captures(&s) {
        let target_norm = c[1].trim().to_string();
        if TASKY.is_match(&target_norm) && !looks_like_url(&target_norm) {
            return None;
        }
        if !OPEN_NAME.is_match(&target_norm) || target_norm.chars().count() > 60 {
            return None;
        }
        let original = strip_verb(raw_trimmed, &["open", "launch", "start", "abre", "abrir", "lanza", "inicia", "ejecuta"])?;
        let original =
            original.trim_start_matches("the ").trim_start_matches("el ").trim_start_matches("la ").trim_end_matches(['.', '!']).trim();
        let target = if looks_like_url(original) && !original.contains("://") && !original.starts_with("mailto:") {
            format!("https://{original}")
        } else {
            original.to_string()
        };
        return Some(InstantMatch { lines: vec![format!("open {}", quote(&target))], kind: "open", scroll_dy: None });
    }
    None
}

/// Text after the first verb of the original phrase (casing kept).
fn strip_verb<'a>(original: &'a str, verbs: &[&str]) -> Option<&'a str> {
    let mut s = original.trim();
    // Drop polite prefixes in the original too.
    for p in ["please ", "por favor ", "Please ", "Por favor "] {
        if let Some(r) = s.strip_prefix(p) {
            s = r.trim_start();
        }
    }
    let lower = s.to_lowercase();
    for v in verbs {
        if lower.starts_with(&format!("{v} ")) {
            return Some(s[v.len()..].trim());
        }
    }
    None
}

static TLD: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^(?:https?://)?[a-z0-9-]+(?:\.[a-z0-9-]+)*\.(?:com|org|net|io|dev|app|es|co|uk|de|fr|it|pt|mx|ar|cl|ai|gg|tv|me|info|edu|gov|eu|us|ca|br|jp|cn|in|xyz|rs|sh|so|page|tech|site|blog)(?:[/?#].*)?$").unwrap()
});

pub fn looks_like_url(s: &str) -> bool {
    let l = s.to_lowercase();
    l.starts_with("http://") || l.starts_with("https://") || l.starts_with("mailto:") || TLD.is_match(&l)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ctx() -> InstantContext {
        InstantContext::new(1000, 800, Platform::Linux)
    }
    fn lines(t: &str) -> Vec<String> {
        match_instant(t, &ctx()).map(|m| m.lines).unwrap_or_default()
    }

    #[test]
    fn scroll_en_es() {
        assert_eq!(lines("scroll down"), vec!["scroll 500 400 0 360"]);
        assert_eq!(lines("Scroll up 2"), vec!["scroll 500 400 0 -240"]);
        assert_eq!(lines("scroll down a bit"), vec!["scroll 500 400 0 120"]);
        assert_eq!(lines("Baja"), vec!["scroll 500 400 0 360"]);
        assert_eq!(lines("sube un poco"), vec!["scroll 500 400 0 -120"]);
        assert_eq!(lines("desplázate hacia abajo"), vec!["scroll 500 400 0 360"]);
        assert_eq!(lines("por favor, baja 5"), vec!["scroll 500 400 0 600"]);
        assert_eq!(lines("page down"), vec!["scroll 500 400 0 680"]);
        assert_eq!(lines("baja una página"), vec!["scroll 500 400 0 680"]);
        assert_eq!(lines("sube media página"), vec!["scroll 500 400 0 -340"]);
    }

    #[test]
    fn tabs_zoom_shortcuts() {
        assert_eq!(lines("next tab"), vec!["press ctrl+tab"]);
        assert_eq!(lines("pestaña anterior"), vec!["press ctrl+shift+tab"]);
        assert_eq!(lines("zoom in"), vec!["press ctrl+="]);
        assert_eq!(lines("aleja"), vec!["press ctrl+-"]);
        assert_eq!(lines("Atrás"), vec!["press alt+left"]);
        assert_eq!(lines("recarga la página"), vec!["press ctrl+r"]);
        assert_eq!(lines("deshacer"), vec!["press ctrl+z"]);
        let mac = InstantContext::new(1000, 800, Platform::Mac);
        assert_eq!(match_instant("new tab", &mac).unwrap().lines, vec!["press cmd+t"]);
        assert_eq!(match_instant("go back", &mac).unwrap().lines, vec!["press cmd+["]);
    }

    #[test]
    fn browser_only_outside_browser() {
        let mut c = ctx();
        c.app = Some("mail".into());
        assert!(match_instant("reload", &c).is_none());
        assert!(match_instant("undo", &c).is_some());
    }

    #[test]
    fn click_press_type_open() {
        assert_eq!(lines("click"), vec!["click 500 400"]);
        assert_eq!(lines("doble clic"), vec!["double 500 400"]);
        assert_eq!(lines("clic derecho"), vec!["click 500 400 right"]);
        assert_eq!(lines("press cmd+t"), vec!["press cmd+t"]);
        assert_eq!(lines("pulsa intro"), vec!["press enter"]);
        assert_eq!(lines("type Hello World"), vec!["type \"Hello World\""]);
        assert_eq!(lines("escribe Hola, ¿qué tal?"), Vec::<String>::new()); // comma: tasky
        assert_eq!(lines("escribe \"Hola, ¿qué tal?\""), vec!["type \"Hola, ¿qué tal?\""]);
        assert_eq!(lines("open Safari"), vec!["open \"Safari\""]);
        assert_eq!(lines("Abre Firefox."), vec!["open \"Firefox\""]);
        assert_eq!(lines("abre github.com/trending"), vec!["open \"https://github.com/trending\""]);
    }

    #[test]
    fn tasks_go_to_the_model() {
        for t in [
            "open Mail and write to Ana",
            "abre Mail y escribe a Ana",
            "type a reply to Anna",
            "escribe un correo a Juan",
            "find Jev in the directory",
            "busca vuelos a Madrid",
        ] {
            assert!(match_instant(t, &ctx()).is_none(), "{t}");
        }
    }

    #[test]
    fn again_within_window() {
        let mut c = ctx();
        assert!(match_instant("again", &c).is_none());
        c.last_scroll = Some((Instant::now(), 360));
        assert_eq!(match_instant("otra vez", &c).unwrap().lines, vec!["scroll 500 400 0 360"]);
        assert_eq!(match_instant("un poco más", &c).unwrap().lines, vec!["scroll 500 400 0 180"]);
    }
}
