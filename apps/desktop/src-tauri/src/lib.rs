//! AstroPilot desktop: tray app, global shortcut, the companion overlay,
//! keys in the OS keychain and the "new version available" notice.

mod keys;
mod state;

use astropilot_core::brain::ConfirmRequest;
use astropilot_core::config::{self, Config};
use astropilot_core::instant::{match_instant, InstantContext};
use astropilot_core::providers::{self, ProviderSpec, VENDORS};
use astropilot_core::safety::Gate;
use astropilot_core::update::{self, ReleaseInfo};
use astropilot_core::{Brain, BrainSettings, Confirmer, Event, Executor, Mode, Platform, Screen};
use astropilot_os::{DemoExecutor, DemoScreen, Recorder, WatchEvent, Watchdog, Window};
use serde::Serialize;
use state::{AppState, HistoryItem};
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, State, WebviewWindow};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutState};
use tauri_plugin_notification::NotificationExt;
use tokio_util::sync::CancellationToken;

type CmdResult<T> = Result<T, String>;

fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

/// Confirmations answered in the window (or the overlay pill).
struct AppConfirmer {
    app: AppHandle,
}

#[async_trait::async_trait]
impl Confirmer for AppConfirmer {
    async fn confirm(&self, req: ConfirmRequest) -> bool {
        let (tx, rx) = tokio::sync::oneshot::channel();
        let st = self.app.state::<AppState>();
        st.confirms.lock().unwrap().insert(req.id, tx);
        // Reaching for the pill is an answer, not taking over; and the app
        // you were in gets the focus back before the next keystroke.
        let watching = st.watch_takeover(false);
        let window = Window::in_front();
        let yes = rx.await.unwrap_or(false);
        if yes {
            if let Some(w) = window.filter(|w| Window::in_front() != Some(*w)) {
                w.focus();
                tokio::time::sleep(Duration::from_millis(250)).await;
            }
        }
        st.watch_takeover(watching);
        yes
    }
}

#[derive(Serialize)]
struct VendorInfo {
    id: &'static str,
    label: &'static str,
    default_model: &'static str,
    key_env: Option<&'static str>,
    local: bool,
    key_saved: bool,
}

#[derive(Serialize)]
struct Snapshot {
    version: &'static str,
    platform: &'static str,
    config: Config,
    lang: &'static str,
    vendors: Vec<VendorInfo>,
    update: Option<ReleaseInfo>,
    skipped_version: Option<String>,
    history: Vec<HistoryItem>,
    routines: Vec<astropilot_core::routines::Routine>,
    running: bool,
    onboarded: bool,
    destination: String,
    data_dir: String,
}

#[tauri::command]
fn get_state(st: State<'_, AppState>) -> Snapshot {
    let cfg = st.cfg.lock().unwrap().clone();
    let saved = st.keys.lock().unwrap().keys.keys().cloned().collect::<Vec<_>>();
    let destination = ProviderSpec::parse(&cfg.provider)
        .map(|s| {
            let v = s.vendor();
            if v.local {
                "this-computer".to_string()
            } else {
                v.label.to_string()
            }
        })
        .unwrap_or_default();
    let app = st.app_file.lock().unwrap().clone();
    Snapshot {
        version: update::CURRENT,
        platform: Platform::current().name(),
        lang: cfg.lang().code(),
        vendors: VENDORS
            .iter()
            .map(|v| VendorInfo {
                id: v.id,
                label: v.label,
                default_model: v.default_model,
                key_env: v.key_env,
                local: v.local,
                key_saved: saved.iter().any(|s| s == v.id),
            })
            .collect(),
        update: st.update.lock().unwrap().clone(),
        skipped_version: app.skipped_version.clone(),
        history: st.history.lock().unwrap().clone(),
        routines: st.routines.lock().unwrap().routines.clone(),
        running: st.current.lock().unwrap().is_some(),
        onboarded: app.onboarded,
        destination,
        data_dir: config::data_dir().display().to_string(),
        config: cfg,
    }
}

#[tauri::command]
fn save_settings(app: AppHandle, st: State<'_, AppState>, config: Config) -> CmdResult<()> {
    let old_hotkey = st.cfg.lock().unwrap().hotkey.clone();
    ProviderSpec::parse(&config.provider).map_err(err)?;
    if config.hotkey != old_hotkey {
        // A shortcut that cannot be registered must not be saved.
        if let Err(e) = register_hotkey(&app, &old_hotkey, &config.hotkey) {
            let _ = register_hotkey(&app, "", &old_hotkey);
            return Err(err(e));
        }
    }
    config.save().map_err(err)?;
    let mut creds = st.keys.lock().unwrap();
    creds.base_urls.extend(config.base_urls.clone());
    *st.cfg.lock().unwrap() = config;
    Ok(())
}

/// Who would get the screen (and the voice) and has not been agreed to yet.
fn missing_consent(st: &AppState, voice: bool) -> Vec<String> {
    let cfg = st.cfg.lock().unwrap();
    let creds = st.keys.lock().unwrap();
    let mut to = providers::recipients(&cfg.provider, &cfg.fallbacks, &creds);
    if voice {
        if let Ok(s) = astropilot_core::stt::SttSpec::parse(&cfg.stt, &creds) {
            if !s.is_local() {
                to.push(format!("{} (voice / voz)", s.vendor));
            }
        }
    }
    to.retain(|w| !cfg.consented.contains(w));
    to
}

#[tauri::command]
fn agree_to_share(st: State<'_, AppState>, to: Vec<String>) -> CmdResult<()> {
    let mut cfg = st.cfg.lock().unwrap();
    for w in to {
        if !cfg.consented.contains(&w) {
            cfg.consented.push(w);
        }
    }
    cfg.save().map_err(err)
}

/// Start listening. Returns once the microphone is really open.
async fn start_listening(app: &AppHandle) -> anyhow::Result<()> {
    let st = app.state::<AppState>();
    {
        // Fail before recording, not after you have spoken.
        let cfg = st.cfg.lock().unwrap();
        let creds = st.keys.lock().unwrap();
        let spec = astropilot_core::stt::SttSpec::parse(&cfg.stt, &creds)?;
        if let Some(v) = &spec.key_vendor {
            anyhow::ensure!(
                creds.key(v).is_some(),
                "voice needs a {v} key, or a local whisper server: see Models & keys / la voz necesita una clave de {v} o un servidor whisper local: mira Modelos y claves"
            );
        }
    }
    let missing = missing_consent(&st, true);
    anyhow::ensure!(missing.is_empty(), "consent:{}", missing.join("|"));
    let rec = tauri::async_runtime::spawn_blocking(Recorder::start).await??;
    *st.recorder.lock().unwrap() = Some(rec);
    let _ = app.emit("listening", true);
    let app2 = app.clone();
    tauri::async_runtime::spawn(async move {
        loop {
            tokio::time::sleep(Duration::from_millis(70)).await;
            let Some(level) = app2.state::<AppState>().recorder.lock().unwrap().as_ref().map(Recorder::level) else { break };
            let _ = app2.emit("mic-level", level);
        }
        let _ = app2.emit("listening", false);
    });
    Ok(())
}

/// Stop listening and return what was said (empty when nothing was).
async fn stop_listening(app: &AppHandle) -> anyhow::Result<String> {
    let st = app.state::<AppState>();
    let Some(rec) = st.recorder.lock().unwrap().take() else { return Ok(String::new()) };
    let clip = tauri::async_runtime::spawn_blocking(move || rec.finish()).await?;
    if clip.seconds < 0.3 {
        return Ok(String::new());
    }
    anyhow::ensure!(
        clip.peak > 0.005,
        "the microphone is silent: is it muted, or not allowed for AstroPilot? / el micrófono no capta nada: ¿está silenciado o sin permiso?"
    );
    let (spec, lang, creds) = {
        let cfg = st.cfg.lock().unwrap();
        let creds = st.keys.lock().unwrap().clone();
        (astropilot_core::stt::SttSpec::parse(&cfg.stt, &creds)?, cfg.stt_language.clone(), creds)
    };
    astropilot_core::stt::transcribe(&spec, &creds, clip.wav, "audio/wav", Some(&lang)).await
}

/// Ask the chosen model for one word: is the key good, and how fast is it?
/// No screenshot is sent. Returns milliseconds.
#[tauri::command]
async fn test_model(st: State<'_, AppState>) -> CmdResult<u64> {
    let planner = {
        let cfg = st.cfg.lock().unwrap();
        let creds = st.keys.lock().unwrap();
        providers::build(&ProviderSpec::parse(&cfg.provider).map_err(err)?, &creds).map_err(err)?
    };
    let t = std::time::Instant::now();
    let req = providers::PlanRequest {
        system: "Reply with the single word ok.".into(),
        user: "Task: ping".into(),
        image_b64: None,
        max_tokens: 2048,
    };
    let ask = async {
        let mut s = planner.stream(req).await?;
        futures::StreamExt::next(&mut s)
            .await
            .unwrap_or_else(|| Err(anyhow::anyhow!("the model answered nothing / el modelo no respondió nada")))
    };
    tokio::time::timeout(Duration::from_secs(45), ask)
        .await
        .map_err(|_| "no answer in 45 s / sin respuesta en 45 s".to_string())?
        .map_err(err)?;
    Ok(t.elapsed().as_millis() as u64)
}

#[tauri::command]
async fn mic_start(app: AppHandle) -> CmdResult<()> {
    start_listening(&app).await.map_err(err)
}

#[tauri::command]
async fn mic_stop(app: AppHandle) -> CmdResult<String> {
    stop_listening(&app).await.map_err(err)
}

#[tauri::command]
fn open_main(app: AppHandle) {
    hide_window(&app, "pill");
    show_main(&app);
}

/// Hold the shortcut to talk, tap it to type.
const TAP: Duration = Duration::from_millis(350);

fn hotkey_down(app: &AppHandle) {
    let st = app.state::<AppState>();
    if st.current.lock().unwrap().is_some() {
        return;
    }
    let mut at = st.hotkey_at.lock().unwrap();
    if at.is_some() {
        return; // key repeat
    }
    *at = Some(std::time::Instant::now());
    drop(at);
    st.remember_target();
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(TAP).await;
        let st = app.state::<AppState>();
        if st.hotkey_at.lock().unwrap().is_none() {
            return; // it was a tap
        }
        show_pill(&app);
        if let Err(e) = start_listening(&app).await {
            voice_failed(&app, &e.to_string());
        } else if st.hotkey_at.lock().unwrap().is_none() {
            finish_voice(&app).await; // released while the microphone was opening
        }
    });
}

fn hotkey_up(app: &AppHandle) {
    let st = app.state::<AppState>();
    let Some(at) = st.hotkey_at.lock().unwrap().take() else { return };
    if at.elapsed() < TAP {
        show_main(app);
        return;
    }
    if st.recorder.lock().unwrap().is_some() {
        let app = app.clone();
        tauri::async_runtime::spawn(async move { finish_voice(&app).await });
    }
}

async fn finish_voice(app: &AppHandle) {
    match stop_listening(app).await {
        Ok(text) if text.is_empty() => hide_window(app, "pill"),
        Ok(text) => {
            if let Err(e) = run_task(app.clone(), text).await {
                voice_failed(app, &e);
            }
        }
        Err(e) => voice_failed(app, &e.to_string()),
    }
}

fn voice_failed(app: &AppHandle, why: &str) {
    hide_window(app, "pill");
    show_main(app);
    let _ = app.emit("voice-failed", why);
}

#[tauri::command]
fn finish_onboarding(st: State<'_, AppState>) -> CmdResult<()> {
    let mut a = st.app_file.lock().unwrap();
    a.onboarded = true;
    a.save().map_err(err)
}

#[tauri::command]
fn save_key(st: State<'_, AppState>, vendor: String, key: String) -> CmdResult<()> {
    let key = key.trim().to_string();
    if key.is_empty() {
        return Err("empty key / clave vacía".into());
    }
    keys::save(&vendor, &key).map_err(err)?;
    st.keys.lock().unwrap().keys.insert(vendor, key);
    Ok(())
}

#[tauri::command]
fn delete_key(st: State<'_, AppState>, vendor: String) -> CmdResult<()> {
    keys::delete(&vendor).map_err(err)?;
    st.keys.lock().unwrap().keys.remove(&vendor);
    Ok(())
}

#[tauri::command]
fn instant_preview(text: String) -> Option<Vec<String>> {
    let ctx = InstantContext::new(1280, 800, Platform::current());
    match_instant(&text, &ctx).map(|m| m.lines)
}

#[tauri::command]
fn answer_confirm(st: State<'_, AppState>, id: u64, yes: bool) {
    if let Some(tx) = st.confirms.lock().unwrap().remove(&id) {
        let _ = tx.send(yes);
    }
}

#[tauri::command]
fn stop(st: State<'_, AppState>) {
    if let Some(c) = st.current.lock().unwrap().take() {
        c.cancel();
    }
    for (_, tx) in st.confirms.lock().unwrap().drain() {
        let _ = tx.send(false);
    }
}

#[tauri::command]
fn save_routine(st: State<'_, AppState>, name: String, triggers: Vec<String>, lines: Vec<String>) -> CmdResult<()> {
    let mut book = st.routines.lock().unwrap();
    book.upsert(&name, triggers, &lines).map_err(err)?;
    book.save().map_err(err)
}

#[tauri::command]
fn delete_routine(st: State<'_, AppState>, name: String) -> CmdResult<bool> {
    let mut book = st.routines.lock().unwrap();
    let removed = book.remove(&name);
    book.save().map_err(err)?;
    Ok(removed)
}

#[tauri::command]
fn clear_history(st: State<'_, AppState>) -> CmdResult<()> {
    st.history.lock().unwrap().clear();
    state::save_history(&[]).map_err(err)
}

#[tauri::command]
fn skip_version(st: State<'_, AppState>, version: String) -> CmdResult<()> {
    let mut a = st.app_file.lock().unwrap();
    a.skipped_version = Some(version);
    a.save().map_err(err)
}

#[tauri::command]
async fn check_update(app: AppHandle, force: bool) -> CmdResult<Option<ReleaseInfo>> {
    run_update_check(&app, force).await.map_err(err)
}

#[tauri::command]
async fn run_task(app: AppHandle, text: String) -> CmdResult<()> {
    let st = app.state::<AppState>();
    if let Some(c) = st.current.lock().unwrap().take() {
        c.cancel();
    }
    let cfg = st.cfg.lock().unwrap().clone();
    let creds = st.keys.lock().unwrap().clone();
    let planner = providers::build_chain(&cfg.provider, &cfg.fallbacks, &creds).map_err(err)?;
    let mut mode = cfg.mode;
    let demo = cfg.provider.starts_with("demo");
    // The demo acts on a simulated desktop, so Drive is harmless there.
    if mode == Mode::Drive && !cfg.allow_drive && !demo {
        return Err("Drive mode is not allowed yet: turn it on in Settings › Safety / El modo Conducir no está permitido: actívalo en Ajustes › Seguridad".into());
    }
    let missing = missing_consent(&st, false);
    if !missing.is_empty() {
        return Err(format!("consent:{}", missing.join("|")));
    }
    let (screen, exec): (Arc<dyn Screen>, Arc<dyn Executor>) = if demo {
        let s = Arc::new(Mutex::new(Default::default()));
        (Arc::new(DemoScreen::new(s.clone())), Arc::new(DemoExecutor { state: s }))
    } else {
        let exec: Arc<dyn Executor> = if mode.acts() {
            if st.watchdog.lock().unwrap().is_none() {
                return Err("AstroPilot cannot listen for Esc twice on this system, so it will not act. Use Dry-run or Guide. / No se puede escuchar Esc dos veces: usa Simulación o Guía.".into());
            }
            st.executor().map_err(err)?
        } else {
            Arc::new(DemoExecutor { state: Arc::new(Mutex::new(Default::default())) })
        };
        (st.screen.clone(), exec)
    };
    if demo && mode == Mode::Background {
        mode = Mode::Drive; // the simulated desktop has no pointer to restore
    }
    let settings = BrainSettings {
        mode,
        lang: cfg.lang(),
        max_steps: cfg.max_steps,
        max_actions: cfg.max_actions,
        confirm_timeout: Duration::from_secs(cfg.confirm_timeout_s),
        app_notes: cfg.app_notes.iter().map(|(k, v)| (k.to_lowercase(), v.clone())).collect(),
        instant: cfg.instant_commands,
        ..Default::default()
    };
    let mut brain = Brain::new(planner, screen, exec, Arc::new(AppConfirmer { app: app.clone() }), Gate::new(cfg.gate()), settings);
    brain.routines = Some(st.routines.clone());
    if cfg.keep_logs {
        brain.journal_dir = Some(config::runs_dir());
    }
    let cancel = CancellationToken::new();
    *st.current.lock().unwrap() = Some(cancel.clone());
    if let Some(w) = &*st.watchdog.lock().unwrap() {
        w.takeover.store(false, Ordering::Relaxed);
    }
    if !demo {
        // (The demo's desktop is imaginary: nothing to point at.)
        show_overlay(&app);
        // Out of the way: the task is about your app, not about this window.
        hide_window(&app, "main");
        show_pill(&app);
        st.focus_target();
        tokio::time::sleep(Duration::from_millis(400)).await;
        // Again, now that it is really on screen: the first time, Linux
        // forgets the click-through while the window is being mapped and the
        // companion would swallow AstroPilot's own clicks.
        if let Some(o) = app.get_webview_window("overlay").filter(|_| astropilot_os::can_be_transparent()) {
            let _ = o.set_ignore_cursor_events(true);
        }
        tokio::time::sleep(Duration::from_millis(60)).await;
        st.watch_takeover(mode == Mode::Drive);
    }

    let app2 = app.clone();
    tauri::async_runtime::spawn(async move {
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<Event>();
        let app3 = app2.clone();
        let forward = tauri::async_runtime::spawn(async move {
            while let Some(ev) = rx.recv().await {
                let _ = app3.emit("brain", &ev);
            }
        });
        let started = std::time::Instant::now();
        let out = brain.run(&text, &tx, cancel).await;
        drop(tx);
        let _ = forward.await;
        let st = app2.state::<AppState>();
        st.current.lock().unwrap().take();
        if let Some(w) = &*st.watchdog.lock().unwrap() {
            w.takeover.store(false, Ordering::Relaxed);
        }
        let item = HistoryItem::new(&text, mode, out.kind, &out.summary, out.executed.clone(), started.elapsed().as_millis() as u64);
        {
            let mut h = st.history.lock().unwrap();
            h.insert(0, item);
            h.truncate(200);
            let _ = state::save_history(&h);
        }
        let _ = app2.emit("history-changed", ());
        if !demo && mode == Mode::DryRun {
            // The plan is the result: show it.
            hide_window(&app2, "pill");
            show_main(&app2);
        }
        // Drawings and the summary stay long enough to be read.
        let read = if mode == Mode::Guide { 12_000 } else { 5_000 };
        tokio::time::sleep(Duration::from_millis(read)).await;
        let st = app2.state::<AppState>();
        if st.current.lock().unwrap().is_none() && st.recorder.lock().unwrap().is_none() && st.hotkey_at.lock().unwrap().is_none() {
            hide_window(&app2, "overlay");
            hide_window(&app2, "pill");
        }
    });
    Ok(())
}

fn show_main(app: &AppHandle) {
    app.state::<AppState>().remember_target();
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.show();
        let _ = w.unminimize();
        let _ = w.set_focus();
    }
}

fn hide_window(app: &AppHandle, label: &str) {
    if let Some(w) = app.get_webview_window(label) {
        let _ = w.hide();
    }
}

/// The display being worked on, primary first like the screen capture.
fn monitor(app: &AppHandle, w: &WebviewWindow) -> Option<tauri::Monitor> {
    let index = app.state::<AppState>().cfg.lock().unwrap().display;
    let primary = w.primary_monitor().ok().flatten();
    if index == 0 {
        return primary;
    }
    let others = w.available_monitors().ok()?.into_iter().filter(|m| Some(m.position()) != primary.as_ref().map(|p| p.position()));
    others.into_iter().nth(index - 1).or(primary)
}

/// The companion covers the whole display and lets every click through.
fn show_overlay(app: &AppHandle) {
    if !astropilot_os::can_be_transparent() {
        return; // the pill still tells what happens
    }
    let Some(o) = app.get_webview_window("overlay") else { return };
    if let Some(m) = monitor(app, &o) {
        let _ = o.set_position(*m.position());
        let _ = o.set_size(*m.size());
        // Positions of commands come in the pointer's units: points on
        // macOS, physical pixels elsewhere.
        let sf = m.scale_factor();
        let mac = cfg!(target_os = "macos");
        let unit = if mac { sf } else { 1.0 };
        let _ = app.emit(
            "overlay-place",
            serde_json::json!({ "x": m.position().x as f64 / unit, "y": m.position().y as f64 / unit, "scale": if mac { 1.0 } else { sf } }),
        );
    }
    // Show first: on Linux a window that was never shown cannot be made
    // click-through, and trying breaks every later window request.
    let _ = o.show();
    let _ = o.set_ignore_cursor_events(true);
}

/// The pill: what is happening, Stop, and the yes/no questions. It never
/// takes the focus from the app you are in.
fn show_pill(app: &AppHandle) {
    let Some(p) = app.get_webview_window("pill") else { return };
    if let Some(m) = monitor(app, &p) {
        let k = m.scale_factor();
        // Keep in step with the size in tauri.conf.json.
        let (w, h, margin) = ((520.0 * k) as i32, (108.0 * k) as i32, (56.0 * k) as i32);
        let x = m.position().x + (m.size().width as i32 - w) / 2;
        let y = m.position().y + m.size().height as i32 - h - margin;
        let _ = p.set_position(tauri::PhysicalPosition::new(x, y));
    }
    let _ = p.show();
}

fn register_hotkey(app: &AppHandle, old: &str, new: &str) -> anyhow::Result<()> {
    let gs = app.global_shortcut();
    if let Ok(o) = old.parse::<Shortcut>() {
        let _ = gs.unregister(o);
    }
    let s: Shortcut = new.parse().map_err(|e| anyhow::anyhow!("shortcut `{new}`: {e}"))?;
    gs.register(s).map_err(|e| anyhow::anyhow!("shortcut `{new}`: {e}"))?;
    Ok(())
}

/// Ask GitHub, remember the answer, tell the window, the tray and the OS.
async fn run_update_check(app: &AppHandle, force: bool) -> anyhow::Result<Option<ReleaseInfo>> {
    let (enabled, pre) = {
        let st = app.state::<AppState>();
        let c = st.cfg.lock().unwrap();
        (c.check_updates, c.include_prereleases)
    };
    if !enabled && !force {
        return Ok(None);
    }
    let client = providers::http_client();
    let found = update::check(&client, update::CURRENT, pre).await?;
    let st = app.state::<AppState>();
    *st.update.lock().unwrap() = found.clone();
    if let Some(r) = &found {
        let skipped = st.app_file.lock().unwrap().skipped_version.clone();
        let _ = app.emit("update-available", r);
        if let Some(item) = st.tray_update_item.lock().unwrap().as_ref() {
            let _ = item.set_text(format!("⬆ Update to v{} / Actualizar", r.version));
            let _ = item.set_enabled(true);
        }
        let mut notified = st.notified_version.lock().unwrap();
        if (force || skipped.as_deref() != Some(&r.version)) && notified.as_deref() != Some(&r.version) {
            *notified = Some(r.version.clone());
            let es = st.cfg.lock().unwrap().lang() == astropilot_core::Lang::Es;
            let (title, body) = if es {
                (
                    format!("AstroPilot {} disponible", r.version),
                    format!("Tienes la {}. Abre AstroPilot para descargar la nueva versión.", update::CURRENT),
                )
            } else {
                (
                    format!("AstroPilot {} is available", r.version),
                    format!("You have {}. Open AstroPilot to download the new version.", update::CURRENT),
                )
            };
            let _ = app.notification().builder().title(title).body(body).show();
        }
    }
    Ok(found)
}

fn on_watch(app: &AppHandle, ev: WatchEvent) {
    let st = app.state::<AppState>();
    let running = st.current.lock().unwrap().is_some();
    if !running {
        return;
    }
    if let Some(c) = st.current.lock().unwrap().take() {
        c.cancel();
    }
    for (_, tx) in st.confirms.lock().unwrap().drain() {
        let _ = tx.send(false);
    }
    let _ = app.emit(
        "watchdog",
        match ev {
            WatchEvent::Stop => "stop",
            WatchEvent::TakeOver => "takeover",
        },
    );
}

pub fn run() {
    let _ = tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::try_from_env("ASTROPILOT_LOG").unwrap_or_else(|_| "warn,enigo=error".into()))
        .try_init();
    let cfg = Config::load();
    let hotkey = cfg.hotkey.clone();

    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| show_main(app)))
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_notification::init())
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(|app, _shortcut, event| match event.state() {
                    ShortcutState::Pressed => hotkey_down(app),
                    ShortcutState::Released => hotkey_up(app),
                })
                .build(),
        )
        .manage(AppState::new(cfg))
        .setup(move |app| {
            let handle = app.handle().clone();
            // Keys from the OS keychain, plus the environment.
            {
                let st = app.state::<AppState>();
                let mut creds = keys::load_all();
                creds.base_urls.extend(st.cfg.lock().unwrap().base_urls.clone());
                *st.keys.lock().unwrap() = creds;
            }
            // Esc twice and take-over.
            {
                let st = app.state::<AppState>();
                let h = handle.clone();
                let wd = Watchdog::start(st.screen_impl.pointer_cell(), st.last_input.clone(), move |ev| on_watch(&h, ev));
                *st.watchdog.lock().unwrap() = wd;
            }
            if let Err(e) = register_hotkey(&handle, "", &hotkey) {
                tracing::warn!("{e}");
            }

            // Tray.
            let open_i = MenuItem::with_id(app, "open", "Open AstroPilot / Abrir", true, None::<&str>)?;
            let stop_i = MenuItem::with_id(app, "stop", "Stop (Esc Esc) / Parar", true, None::<&str>)?;
            let upd_i = MenuItem::with_id(app, "update", "Check for updates / Buscar actualizaciones", true, None::<&str>)?;
            let quit_i = MenuItem::with_id(app, "quit", "Quit / Salir", true, None::<&str>)?;
            let sep = PredefinedMenuItem::separator(app)?;
            let menu = Menu::with_items(app, &[&open_i, &stop_i, &sep, &upd_i, &quit_i])?;
            *app.state::<AppState>().tray_update_item.lock().unwrap() = Some(upd_i.clone());
            let mut tray = TrayIconBuilder::with_id("astropilot").tooltip("AstroPilot").menu(&menu).show_menu_on_left_click(false);
            match tauri::image::Image::from_bytes(include_bytes!("../icons/tray.png")) {
                Ok(img) => tray = tray.icon_templated(img),
                Err(_) => {
                    if let Some(icon) = app.default_window_icon() {
                        tray = tray.icon(icon.clone());
                    }
                }
            }
            tray.on_menu_event(|app, ev| match ev.id.as_ref() {
                "open" => show_main(app),
                "stop" => stop(app.state::<AppState>()),
                "update" => {
                    let st = app.state::<AppState>();
                    let known = st.update.lock().unwrap().clone();
                    match known {
                        Some(r) => {
                            show_main(app);
                            let _ = app.emit("update-available", &r);
                        }
                        None => {
                            let a = app.clone();
                            tauri::async_runtime::spawn(async move {
                                let found = run_update_check(&a, true).await;
                                let _ = a.emit("update-checked", found.ok().flatten().is_some());
                            });
                        }
                    }
                }
                "quit" => app.exit(0),
                _ => {}
            })
            .on_tray_icon_event(|tray, ev| {
                if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = ev {
                    let app = tray.app_handle();
                    match app.get_webview_window("main") {
                        Some(w) if w.is_visible().unwrap_or(false) && w.is_focused().unwrap_or(false) => {
                            let _ = w.hide();
                        }
                        _ => show_main(app),
                    }
                }
            })
            .build(app)?;

            // Update check: shortly after start, then every 6 hours.
            let h = handle.clone();
            tauri::async_runtime::spawn(async move {
                tokio::time::sleep(Duration::from_secs(4)).await;
                loop {
                    if let Err(e) = run_update_check(&h, false).await {
                        tracing::info!("update check: {e}");
                    }
                    tokio::time::sleep(update::CHECK_EVERY).await;
                }
            });
            Ok(())
        })
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                if window.label() == "main" {
                    api.prevent_close();
                    let _ = window.hide();
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            get_state,
            save_settings,
            finish_onboarding,
            save_key,
            delete_key,
            instant_preview,
            answer_confirm,
            stop,
            save_routine,
            delete_routine,
            clear_history,
            skip_version,
            check_update,
            agree_to_share,
            test_model,
            mic_start,
            mic_stop,
            open_main,
            run_task
        ])
        .run(tauri::generate_context!())
        .expect("error while running AstroPilot");
}
