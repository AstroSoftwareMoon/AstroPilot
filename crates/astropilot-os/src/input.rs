//! Real input with enigo, on a dedicated thread (some platforms need input
//! objects to stay on one thread).

use crate::controls::Controls;
use astropilot_core::brain::{Covering, ElementAction};
use astropilot_core::grammar::{Command, MouseButton};
use astropilot_core::instant::normalize;
use astropilot_core::{Element, Executor, Frame, Mode};
use async_trait::async_trait;
use enigo::{Axis, Button, Coordinate, Direction, Enigo, Key, Keyboard, Mouse, Settings};
use std::collections::HashSet;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{mpsc, Arc};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

type Job = (Command, Frame, Mode, tokio::sync::oneshot::Sender<anyhow::Result<()>>);

enum Msg {
    Run(Box<Job>),
    ReleaseAll(tokio::sync::oneshot::Sender<()>),
}

/// Posts mouse and keyboard input. In Background mode the pointer is put back
/// where it was after every action.
pub struct DesktopExecutor {
    tx: mpsc::Sender<Msg>,
    /// Milliseconds since the epoch of the last input we posted; the watchdog
    /// ignores input around this time so it does not stop itself.
    pub last_input: Arc<AtomicU64>,
    controls: Option<Arc<Controls>>,
}

/// Stored while an action is under way: later than any time.
const ACTING: u64 = u64::MAX;

pub(crate) fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

impl DesktopExecutor {
    pub fn new() -> anyhow::Result<Self> {
        Self::with_clock(Arc::new(AtomicU64::new(0)))
    }

    /// Like `new`, sharing the "last own input" clock with a watchdog.
    pub fn with_clock(last_input: Arc<AtomicU64>) -> anyhow::Result<Self> {
        let (tx, rx) = mpsc::channel::<Msg>();
        let (ready_tx, ready_rx) = mpsc::channel::<anyhow::Result<()>>();
        let li = last_input.clone();
        std::thread::Builder::new().name("astropilot-input".into()).spawn(move || {
            let settings = Settings { release_keys_when_dropped: true, linux_delay: 4, ..Default::default() };
            let mut enigo = match Enigo::new(&settings) {
                Ok(e) => {
                    let _ = ready_tx.send(Ok(()));
                    e
                }
                Err(e) => {
                    let _ = ready_tx.send(Err(anyhow::anyhow!(
                        "cannot post input: {e}. On macOS allow Accessibility for AstroPilot / no se puede enviar entrada: permite Accesibilidad"
                    )));
                    return;
                }
            };
            let mut held_keys: HashSet<String> = HashSet::new();
            let mut held_button: Option<Button> = None;
            for msg in rx {
                match msg {
                    Msg::Run(job) => {
                        let (cmd, frame, mode, reply) = *job;
                        // For as long as it takes: a long text is typed for seconds.
                        li.store(ACTING, Ordering::Relaxed);
                        let restore = if mode == Mode::Background { enigo.location().ok() } else { None };
                        let r = run(&mut enigo, &cmd, &frame, mode, &mut held_keys, &mut held_button);
                        if let Some((x, y)) = restore {
                            if held_button.is_none() {
                                let _ = enigo.move_mouse(x, y, Coordinate::Abs);
                            }
                        }
                        // X11 queues keys and plays them with a delay. Asking
                        // for something waits until the queue is done, so
                        // "executed" means it happened.
                        if cfg!(target_os = "linux") {
                            let _ = enigo.location();
                        }
                        li.store(now_ms(), Ordering::Relaxed);
                        let _ = reply.send(r);
                    }
                    Msg::ReleaseAll(reply) => {
                        for k in held_keys.drain() {
                            if let Ok(key) = to_key(&k) {
                                let _ = enigo.key(key, Direction::Release);
                            }
                        }
                        if let Some(b) = held_button.take() {
                            let _ = enigo.button(b, Direction::Release);
                        }
                        let _ = reply.send(());
                    }
                }
            }
        })?;
        ready_rx.recv().map_err(|_| anyhow::anyhow!("input thread failed to start"))??;
        Ok(Self { tx, last_input, controls: None })
    }
}

impl DesktopExecutor {
    /// Act on controls without the pointer, through the same tree the screen reads.
    pub fn with_controls(mut self, controls: Arc<Controls>) -> Self {
        self.controls = Some(controls);
        self
    }
}

#[async_trait]
impl Executor for DesktopExecutor {
    fn covering(&self, x: i32, y: i32) -> Covering {
        crate::focus::covering(x, y)
    }

    async fn act_on(&self, el: &Element, action: &ElementAction) -> anyhow::Result<bool> {
        match &self.controls {
            Some(c) => c.act(el, action).await,
            None => Ok(false),
        }
    }

    async fn execute(&self, cmd: &Command, frame: &Frame, mode: Mode) -> anyhow::Result<()> {
        if !mode.acts() {
            return Ok(());
        }
        let (tx, rx) = tokio::sync::oneshot::channel();
        self.tx.send(Msg::Run(Box::new((cmd.clone(), frame.clone(), mode, tx)))).map_err(|_| anyhow::anyhow!("input thread stopped"))?;
        rx.await.map_err(|_| anyhow::anyhow!("input thread stopped"))?
    }

    async fn release_all(&self) {
        let (tx, rx) = tokio::sync::oneshot::channel();
        if self.tx.send(Msg::ReleaseAll(tx)).is_ok() {
            let _ = rx.await;
        }
    }
}

fn button(b: MouseButton) -> Button {
    match b {
        MouseButton::Left => Button::Left,
        MouseButton::Right => Button::Right,
        MouseButton::Middle => Button::Middle,
    }
}

pub fn to_key(k: &str) -> anyhow::Result<Key> {
    Ok(match k {
        "cmd" => Key::Meta,
        "ctrl" => Key::Control,
        "alt" => Key::Alt,
        "shift" => Key::Shift,
        "enter" => Key::Return,
        "escape" => Key::Escape,
        "tab" => Key::Tab,
        "space" => Key::Space,
        "backspace" => Key::Backspace,
        "delete" => Key::Delete,
        "up" => Key::UpArrow,
        "down" => Key::DownArrow,
        "left" => Key::LeftArrow,
        "right" => Key::RightArrow,
        "home" => Key::Home,
        "end" => Key::End,
        "pageup" => Key::PageUp,
        "pagedown" => Key::PageDown,
        "capslock" => Key::CapsLock,
        "f1" => Key::F1,
        "f2" => Key::F2,
        "f3" => Key::F3,
        "f4" => Key::F4,
        "f5" => Key::F5,
        "f6" => Key::F6,
        "f7" => Key::F7,
        "f8" => Key::F8,
        "f9" => Key::F9,
        "f10" => Key::F10,
        "f11" => Key::F11,
        "f12" => Key::F12,
        other => {
            let mut cs = other.chars();
            match (cs.next(), cs.next()) {
                (Some(c), None) => Key::Unicode(c),
                _ => anyhow::bail!("key `{other}` is not supported here / tecla no compatible"),
            }
        }
    })
}

fn pause(ms: u64) {
    std::thread::sleep(Duration::from_millis(ms));
}

fn run(
    enigo: &mut Enigo,
    cmd: &Command,
    frame: &Frame,
    mode: Mode,
    held_keys: &mut HashSet<String>,
    held_button: &mut Option<Button>,
) -> anyhow::Result<()> {
    let e = |r: Result<(), enigo::InputError>| r.map_err(|e| anyhow::anyhow!("input failed: {e}"));
    match cmd {
        Command::Move { x, y } => {
            let (sx, sy) = frame.to_screen(*x, *y);
            e(enigo.move_mouse(sx, sy, Coordinate::Abs))?;
        }
        Command::Click { x, y, button: b, count, .. } => {
            let (sx, sy) = frame.to_screen(*x, *y);
            e(enigo.move_mouse(sx, sy, Coordinate::Abs))?;
            pause(30);
            for i in 0..*count {
                if i > 0 {
                    pause(60);
                }
                e(enigo.button(button(*b), Direction::Click))?;
            }
        }
        Command::Drag { x1, y1, x2, y2 } => {
            let (ax, ay) = frame.to_screen(*x1, *y1);
            let (bx, by) = frame.to_screen(*x2, *y2);
            e(enigo.move_mouse(ax, ay, Coordinate::Abs))?;
            pause(40);
            e(enigo.button(Button::Left, Direction::Press))?;
            let steps = 14;
            for i in 1..=steps {
                let t = i as f64 / steps as f64;
                let px = ax + ((bx - ax) as f64 * t).round() as i32;
                let py = ay + ((by - ay) as f64 * t).round() as i32;
                e(enigo.move_mouse(px, py, Coordinate::Abs))?;
                pause(12);
            }
            e(enigo.button(Button::Left, Direction::Release))?;
        }
        Command::Scroll { x, y, dx, dy } => {
            let (sx, sy) = frame.to_screen(*x, *y);
            e(enigo.move_mouse(sx, sy, Coordinate::Abs))?;
            let notches = |v: i32| {
                let n = (v as f64 / 120.0).round() as i32;
                if n == 0 {
                    v.signum()
                } else {
                    n.clamp(-60, 60)
                }
            };
            if *dy != 0 {
                e(enigo.scroll(notches(*dy), Axis::Vertical))?;
            }
            if *dx != 0 {
                e(enigo.scroll(notches(*dx), Axis::Horizontal))?;
            }
        }
        Command::Type { text } => {
            for (i, part) in text.split('\n').enumerate() {
                if i > 0 {
                    e(enigo.key(Key::Return, Direction::Click))?;
                }
                if !part.is_empty() {
                    e(enigo.text(part))?;
                }
            }
        }
        Command::Press { keys } => {
            let (mods, rest): (Vec<&String>, Vec<&String>) =
                keys.iter().partition(|k| matches!(k.as_str(), "cmd" | "ctrl" | "alt" | "shift"));
            let mods: Vec<Key> = mods.iter().map(|k| to_key(k)).collect::<anyhow::Result<_>>()?;
            let main: Vec<Key> = rest.iter().map(|k| to_key(k)).collect::<anyhow::Result<_>>()?;
            for m in &mods {
                e(enigo.key(*m, Direction::Press))?;
            }
            let mut res = Ok(());
            if main.is_empty() {
                // A lone modifier: tap it.
            } else {
                for k in &main {
                    res = e(enigo.key(*k, Direction::Click));
                    if res.is_err() {
                        break;
                    }
                }
            }
            for m in mods.iter().rev() {
                let _ = enigo.key(*m, Direction::Release);
            }
            res?;
        }
        Command::Hold { key } => {
            e(enigo.key(to_key(key)?, Direction::Press))?;
            held_keys.insert(key.clone());
        }
        Command::Release { key } => {
            e(enigo.key(to_key(key)?, Direction::Release))?;
            held_keys.remove(key);
        }
        Command::HoldMouse { button: b } => {
            e(enigo.button(button(*b), Direction::Press))?;
            *held_button = Some(button(*b));
        }
        Command::ReleaseMouse => {
            let b = held_button.take().unwrap_or(Button::Left);
            e(enigo.button(b, Direction::Release))?;
        }
        Command::Open { target } => open_target(target, mode)?,
        _ => {}
    }
    Ok(())
}

fn expand_home(t: &str) -> String {
    if let Some(rest) = t.strip_prefix("~/") {
        let home = std::env::var("HOME").or_else(|_| std::env::var("USERPROFILE")).unwrap_or_default();
        return format!("{home}/{rest}");
    }
    t.to_string()
}

/// Open an app by name, a folder, a file or a URL.
pub fn open_target(target: &str, mode: Mode) -> anyhow::Result<()> {
    let t = target.trim();
    let lower = t.to_lowercase();
    if lower.starts_with("http://") || lower.starts_with("https://") || lower.starts_with("mailto:") {
        return open::that_detached(t).map_err(|e| anyhow::anyhow!("cannot open {t}: {e}"));
    }
    let path = expand_home(t);
    if std::path::Path::new(&path).exists() {
        return open::that_detached(&path).map_err(|e| anyhow::anyhow!("cannot open {t}: {e}"));
    }
    // Well-known folders by name.
    let home = std::env::var("HOME").or_else(|_| std::env::var("USERPROFILE")).unwrap_or_default();
    for (names, dir) in [
        (&["downloads", "descargas"][..], "Downloads"),
        (&["documents", "documentos"][..], "Documents"),
        (&["desktop", "escritorio"][..], "Desktop"),
        (&["pictures", "imagenes", "imágenes"][..], "Pictures"),
        (&["music", "musica", "música"][..], "Music"),
        (&["home", "inicio", "carpeta personal"][..], ""),
    ] {
        let l = lower.trim_end_matches(" folder").trim_start_matches("carpeta de ").trim_start_matches("la carpeta ");
        if names.contains(&l) {
            let p = if dir.is_empty() { home.clone() } else { format!("{home}/{dir}") };
            return open::that_detached(&p).map_err(|e| anyhow::anyhow!("cannot open {p}: {e}"));
        }
    }
    open_app(t, mode)
}

#[cfg(target_os = "macos")]
fn open_app(name: &str, mode: Mode) -> anyhow::Result<()> {
    let mut c = std::process::Command::new("open");
    if mode == Mode::Background {
        c.arg("-g");
    }
    let st = c.arg("-a").arg(name).status()?;
    anyhow::ensure!(st.success(), "no app called {name} / no hay ninguna app llamada {name}");
    Ok(())
}

/// Start-menu shortcuts by name. Nothing goes through a shell, so a name like
/// `x & del …` is only a name that matches nothing.
#[cfg(target_os = "windows")]
fn open_app(name: &str, _mode: Mode) -> anyhow::Result<()> {
    let roots = ["ProgramData", "APPDATA"]
        .iter()
        .filter_map(std::env::var_os)
        .map(|d| std::path::PathBuf::from(d).join("Microsoft\\Windows\\Start Menu\\Programs"));
    let mut found = Vec::new();
    for r in roots {
        walk(&r, 4, &mut |p| {
            if p.extension().is_some_and(|e| e.eq_ignore_ascii_case("lnk") || e.eq_ignore_ascii_case("url")) {
                if let Some(stem) = p.file_stem() {
                    found.push((stem.to_string_lossy().to_string(), p.to_path_buf()));
                }
            }
        });
    }
    if let Some(p) = best_match(&found, name) {
        return open::that_detached(p).map_err(|e| anyhow::anyhow!("cannot open {name}: {e}"));
    }
    // Built-in tools that have no shortcut of their own.
    let exe = match normalize(name).as_str() {
        "notepad" | "bloc de notas" => "notepad.exe",
        "calculator" | "calculadora" => "calc.exe",
        "paint" => "mspaint.exe",
        "explorer" | "file explorer" | "explorador" | "explorador de archivos" => "explorer.exe",
        "task manager" | "administrador de tareas" => "taskmgr.exe",
        "settings" | "configuracion" | "ajustes" => return open::that_detached("ms-settings:").map_err(Into::into),
        "edge" | "microsoft edge" => return open::that_detached("microsoft-edge:").map_err(Into::into),
        _ => anyhow::bail!("no app called {name} / no hay ninguna app llamada {name}"),
    };
    std::process::Command::new(exe).spawn()?;
    Ok(())
}

/// Installed applications by their visible name in any language (`.desktop`
/// files). A bare program name is never run: `open "reboot"` finds no app.
#[cfg(not(any(target_os = "macos", target_os = "windows")))]
fn open_app(name: &str, _mode: Mode) -> anyhow::Result<()> {
    use std::path::PathBuf;
    let home = std::env::var("HOME").unwrap_or_default();
    let data = std::env::var("XDG_DATA_DIRS").unwrap_or_else(|_| "/usr/local/share:/usr/share".into());
    let mut roots = vec![
        PathBuf::from(&home).join(".local/share"),
        PathBuf::from("/var/lib/flatpak/exports/share"),
        PathBuf::from("/var/lib/snapd/desktop"),
    ];
    roots.extend(data.split(':').map(PathBuf::from));
    let mut found: Vec<(String, PathBuf)> = Vec::new();
    for r in roots {
        walk(&r.join("applications"), 2, &mut |p| {
            if p.extension().is_none_or(|e| e != "desktop") {
                return;
            }
            let Ok(text) = std::fs::read_to_string(p) else { return };
            let entry = text.split("\n[").next().unwrap_or_default();
            if entry.lines().any(|l| l.trim() == "NoDisplay=true" || l.trim() == "Hidden=true") {
                return;
            }
            for l in entry.lines() {
                if let Some((k, v)) = l.split_once('=') {
                    if k == "Name" || k.starts_with("Name[") || k == "GenericName" {
                        found.push((v.trim().to_string(), p.to_path_buf()));
                    }
                }
            }
            if let Some(stem) = p.file_stem() {
                found.push((stem.to_string_lossy().to_string(), p.to_path_buf()));
            }
        });
    }
    let p = best_match(&found, name).ok_or_else(|| anyhow::anyhow!("no app called {name} / no hay ninguna app llamada {name}"))?;
    let id = p.file_name().unwrap_or_default();
    let ok =
        std::process::Command::new("gtk-launch").arg(id).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).status();
    if ok.map(|s| s.success()).unwrap_or(false) {
        return Ok(());
    }
    let st = std::process::Command::new("gio")
        .arg("launch")
        .arg(&p)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()?;
    anyhow::ensure!(st.success(), "could not start {name} / no se pudo abrir {name}");
    Ok(())
}

#[cfg(not(target_os = "macos"))]
fn walk(dir: &std::path::Path, depth: u8, f: &mut dyn FnMut(&std::path::Path)) {
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let p = e.path();
        if p.is_dir() {
            if depth > 0 {
                walk(&p, depth - 1, f);
            }
        } else {
            f(&p);
        }
    }
}

/// Exact name first, then the shortest name that starts with it or contains
/// it as whole words ("chrome" → "Google Chrome").
#[cfg_attr(target_os = "macos", allow(dead_code))]
fn best_match(found: &[(String, std::path::PathBuf)], name: &str) -> Option<std::path::PathBuf> {
    let want = normalize(name);
    if want.len() < 2 {
        return None;
    }
    let rank = |n: &str| {
        let n = normalize(n);
        if n == want {
            Some(0)
        } else if n.starts_with(&format!("{want} ")) {
            Some(1)
        } else if n.ends_with(&format!(" {want}")) || n.contains(&format!(" {want} ")) {
            Some(2)
        } else {
            None
        }
    };
    found.iter().filter_map(|(n, p)| rank(n).map(|r| ((r, n.len()), p))).min_by_key(|(r, _)| *r).map(|(_, p)| p.clone())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn apps_by_name() {
        let f: Vec<(String, std::path::PathBuf)> = ["Google Chrome", "Files", "Files Backup", "Calculadora", "Visual Studio Code"]
            .iter()
            .map(|n| (n.to_string(), n.into()))
            .collect();
        let m = |n: &str| best_match(&f, n).map(|p| p.display().to_string());
        assert_eq!(m("chrome").as_deref(), Some("Google Chrome"));
        assert_eq!(m("files").as_deref(), Some("Files"));
        assert_eq!(m("CALCULADORA").as_deref(), Some("Calculadora"));
        assert_eq!(m("reboot"), None);
        assert_eq!(m("files & del *"), None);
    }
}
