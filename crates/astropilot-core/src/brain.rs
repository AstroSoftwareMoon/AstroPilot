//! The agent loop.
//!
//! ```text
//! capture ─► instant command? ──yes──► gate ─► executor
//!    │            │no
//!    │            ▼
//!    │      planner streams text ─► each complete line ─► gate ─► executor
//!    │                                                       │
//!    └──────────── wait until the screen settles ◄───────────┘
//! ```
//!
//! Lines run as they stream in, so the first click happens while the model is
//! still writing the second line. After a turn the brain waits until the
//! screen actually changed (difference hash) instead of sleeping a fixed time.

use crate::frame::Frame;
use crate::grammar::{Command, LineParser, ParseError};
use crate::i18n::Lang;
use crate::instant::{match_instant, InstantContext};
use crate::journal::{Journal, Record};
use crate::mode::Mode;
use crate::platform::Platform;
use crate::prompt;
use crate::providers::{PlanRequest, Planner};
use crate::routines::RoutineBook;
use crate::safety::{Gate, GateContext, Verdict};
use async_trait::async_trait;
use futures::StreamExt;
use serde::Serialize;
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::sync::mpsc::UnboundedSender;
use tokio_util::sync::CancellationToken;

/// Gives the brain pictures of the screen.
#[async_trait]
pub trait Screen: Send + Sync {
    async fn capture(&self) -> anyhow::Result<Frame>;
    /// Name of the app in front, when the platform can tell.
    fn front_app(&self) -> Option<String> {
        None
    }
    /// Pointer position in screen points.
    fn pointer(&self) -> Option<(i32, i32)> {
        None
    }
}

/// Turns commands into input.
#[async_trait]
pub trait Executor: Send + Sync {
    async fn execute(&self, cmd: &Command, frame: &Frame, mode: Mode) -> anyhow::Result<()>;
    /// Let go of every held key and button.
    async fn release_all(&self) {}
}

/// Asks the user. No answer before the timeout means no.
#[async_trait]
pub trait Confirmer: Send + Sync {
    async fn confirm(&self, req: ConfirmRequest) -> bool;
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct ConfirmRequest {
    pub id: u64,
    pub line: String,
    pub reason: String,
    pub timeout_s: u64,
    pub screen: Option<(i32, i32)>,
}

/// Always says no. Used by headless runs without `--yes`.
pub struct DenyAll;
#[async_trait]
impl Confirmer for DenyAll {
    async fn confirm(&self, _: ConfirmRequest) -> bool {
        false
    }
}

/// Always says yes. Only for tests and `--yes`.
pub struct AllowAll;
#[async_trait]
impl Confirmer for AllowAll {
    async fn confirm(&self, _: ConfirmRequest) -> bool {
        true
    }
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Event {
    Started { task_id: u64, text: String, mode: Mode, model: String, destination: String },
    Instant { kind: String },
    Thinking { step: u32 },
    Line { raw: String, verb: String, label: Option<String>, screen: Option<(i32, i32)> },
    Executed { raw: String, ms: u64 },
    Shown { raw: String },
    Refused { raw: String, reason: String },
    AskConfirm { request: ConfirmRequest },
    Confirmed { id: u64, yes: bool },
    Invalid { raw: String, error: String },
    Say { text: String },
    Note { text: String },
    Ink { raw: String, screen: Option<(i32, i32)> },
    Finished { task_id: u64, outcome: OutcomeKind, summary: String, steps: u32, actions: u32, ms: u64 },
    Error { message: String },
}

#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum OutcomeKind {
    Done,
    Planned,
    Stopped,
    Declined,
    Refused,
    StepLimit,
    Failed,
}

#[derive(Debug, Clone, Serialize)]
pub struct Outcome {
    pub kind: OutcomeKind,
    pub summary: String,
    pub steps: u32,
    pub actions: u32,
    /// Lines that ran (or would have run, in dry-run), for saving as a routine.
    pub executed: Vec<String>,
    pub ms: u64,
}

#[derive(Debug, Clone)]
pub struct BrainSettings {
    pub mode: Mode,
    pub lang: Lang,
    pub platform: Platform,
    pub max_steps: u32,
    pub max_actions: u32,
    pub max_tokens: u32,
    pub confirm_timeout: Duration,
    pub settle: Duration,
    /// Notes per app name (lowercase).
    pub app_notes: HashMap<String, Vec<String>>,
    pub instant: bool,
}

impl Default for BrainSettings {
    fn default() -> Self {
        Self {
            mode: Mode::DryRun,
            lang: Lang::En,
            platform: Platform::current(),
            max_steps: 12,
            max_actions: 60,
            max_tokens: 1024,
            confirm_timeout: Duration::from_secs(30),
            settle: Duration::from_millis(1500),
            app_notes: HashMap::new(),
            instant: true,
        }
    }
}

pub struct Brain {
    pub planner: Arc<dyn Planner>,
    pub screen: Arc<dyn Screen>,
    pub executor: Arc<dyn Executor>,
    pub confirmer: Arc<dyn Confirmer>,
    pub gate: Gate,
    pub settings: BrainSettings,
    pub routines: Option<Arc<Mutex<RoutineBook>>>,
    pub journal_dir: Option<std::path::PathBuf>,
    last_scroll: Mutex<Option<(Instant, i32)>>,
}

static TASK_IDS: AtomicU64 = AtomicU64::new(1);
static CONFIRM_IDS: AtomicU64 = AtomicU64::new(1);

/// State of one task while it runs.
struct Run<'a> {
    task: &'a str,
    events: &'a UnboundedSender<Event>,
    cancel: &'a CancellationToken,
    announced: Option<String>,
    history: Vec<String>,
    notes: Vec<String>,
    executed: Vec<String>,
    actions: u32,
    acted_this_turn: bool,
    finished: Option<(OutcomeKind, String)>,
    journal: Journal,
    started: Instant,
}

impl Run<'_> {
    fn emit(&self, e: Event) {
        let _ = self.events.send(e);
    }
}

impl Brain {
    pub fn new(
        planner: Arc<dyn Planner>,
        screen: Arc<dyn Screen>,
        executor: Arc<dyn Executor>,
        confirmer: Arc<dyn Confirmer>,
        gate: Gate,
        settings: BrainSettings,
    ) -> Self {
        Self {
            planner,
            screen,
            executor,
            confirmer,
            gate,
            settings,
            routines: None,
            journal_dir: None,
            last_scroll: Mutex::new(None),
        }
    }

    fn app_notes(&self, app: Option<&str>) -> Vec<String> {
        let Some(app) = app else { return Vec::new() };
        let a = app.to_lowercase();
        self.settings
            .app_notes
            .iter()
            .filter(|(k, _)| a.contains(k.as_str()))
            .flat_map(|(_, v)| v.clone())
            .collect()
    }

    /// Run one task to the end.
    pub async fn run(&self, task: &str, events: &UnboundedSender<Event>, cancel: CancellationToken) -> Outcome {
        self.run_inner(task, None, events, cancel).await
    }

    /// Run fixed command lines (from another agent over MCP, or a routine)
    /// through the same gate and mode, with no model. `task` describes them
    /// for the gate's intent check.
    pub async fn run_lines(&self, task: &str, lines: &[String], events: &UnboundedSender<Event>, cancel: CancellationToken) -> Outcome {
        self.run_inner(task, Some(lines), events, cancel).await
    }

    async fn run_inner(&self, task: &str, lines: Option<&[String]>, events: &UnboundedSender<Event>, cancel: CancellationToken) -> Outcome {
        let task_id = TASK_IDS.fetch_add(1, Ordering::Relaxed);
        let mut run = Run {
            task,
            events,
            cancel: &cancel,
            announced: None,
            history: Vec::new(),
            notes: Vec::new(),
            executed: Vec::new(),
            actions: 0,
            acted_this_turn: false,
            finished: None,
            journal: Journal::new(self.journal_dir.as_deref(), task_id),
            started: Instant::now(),
        };
        run.emit(Event::Started {
            task_id,
            text: task.to_string(),
            mode: self.settings.mode,
            model: self.planner.name(),
            destination: self.planner.destination(),
        });
        run.journal.push(Record::new("task").text(task).field("mode", self.settings.mode.as_str()).field("model", &self.planner.name()));

        let mut steps = 0;
        let kind = match lines {
            None => self.drive(&mut run, &mut steps).await,
            Some(lines) => match self.screen.capture().await {
                Ok(frame) => self.run_fixed(&mut run, &frame, lines).await,
                Err(e) => {
                    run.emit(Event::Error { message: format!("screen capture failed / no se pudo capturar la pantalla: {e}") });
                    OutcomeKind::Failed
                }
            },
        };
        self.executor.release_all().await;
        let (kind, summary) = match run.finished.take() {
            Some(f) => f,
            None => (kind, String::new()),
        };
        let ms = run.started.elapsed().as_millis() as u64;
        run.emit(Event::Finished { task_id, outcome: kind, summary: summary.clone(), steps, actions: run.actions, ms });
        run.journal.push(Record::new("finished").field("outcome", &format!("{kind:?}")).text(&summary).ms(ms));
        run.journal.flush();
        Outcome { kind, summary, steps, actions: run.actions, executed: run.executed, ms }
    }

    async fn drive(&self, run: &mut Run<'_>, steps: &mut u32) -> OutcomeKind {
        // First frame: needed for instant commands, coordinates and the model.
        let t0 = Instant::now();
        let mut frame = match self.screen.capture().await {
            Ok(f) => f,
            Err(e) => {
                run.emit(Event::Error { message: format!("screen capture failed / no se pudo capturar la pantalla: {e}") });
                return OutcomeKind::Failed;
            }
        };
        run.journal.push(Record::new("capture").ms(t0.elapsed().as_millis() as u64));

        // Routines and instant commands: no model at all.
        if self.settings.instant && self.settings.mode != Mode::Guide {
            if let Some(lines) = self.routine_lines(run.task) {
                run.emit(Event::Instant { kind: "routine".into() });
                return self.run_fixed(run, &frame, &lines).await;
            }
            let ctx = self.instant_context(&frame);
            if let Some(m) = match_instant(run.task, &ctx) {
                run.emit(Event::Instant { kind: m.kind.to_string() });
                if let Some(dy) = m.scroll_dy {
                    *self.last_scroll.lock().unwrap() = Some((Instant::now(), dy));
                }
                return self.run_fixed(run, &frame, &m.lines).await;
            }
        }

        loop {
            if run.cancel.is_cancelled() {
                return OutcomeKind::Stopped;
            }
            if *steps >= self.settings.max_steps {
                return OutcomeKind::StepLimit;
            }
            *steps += 1;
            run.acted_this_turn = false;
            run.emit(Event::Thinking { step: *steps });
            let app = self.screen.front_app();
            let req = PlanRequest {
                system: prompt::system_prompt(self.settings.platform, self.settings.mode, self.settings.lang, &self.app_notes(app.as_deref())),
                user: prompt::user_message(
                    run.task,
                    *steps,
                    self.settings.max_steps,
                    Some((frame.width, frame.height)),
                    app.as_deref(),
                    self.settings.mode,
                    self.settings.lang,
                    &run.history,
                    &run.notes,
                ),
                image_b64: Some(frame.base64()),
                max_tokens: self.settings.max_tokens,
                temperature: 0.2,
            };
            let t_req = Instant::now();
            let stream = tokio::select! {
                s = self.planner.stream(req) => s,
                _ = run.cancel.cancelled() => return OutcomeKind::Stopped,
            };
            let mut stream = match stream {
                Ok(s) => s,
                Err(e) => {
                    run.emit(Event::Error { message: e.to_string() });
                    return OutcomeKind::Failed;
                }
            };
            let mut parser = LineParser::new();
            let mut first_token = true;
            let mut any_line = false;
            loop {
                let chunk = tokio::select! {
                    c = stream.next() => c,
                    _ = run.cancel.cancelled() => return OutcomeKind::Stopped,
                };
                let Some(chunk) = chunk else { break };
                let chunk = match chunk {
                    Ok(c) => c,
                    Err(e) => {
                        run.emit(Event::Error { message: e.to_string() });
                        return OutcomeKind::Failed;
                    }
                };
                if first_token {
                    first_token = false;
                    run.journal.push(Record::new("first_token").ms(t_req.elapsed().as_millis() as u64));
                }
                for line in parser.push(&chunk) {
                    any_line = true;
                    if let Some(k) = self.handle(run, &frame, app.as_deref(), line.raw, line.result).await {
                        return k;
                    }
                    if run.finished.is_some() {
                        return OutcomeKind::Done;
                    }
                }
            }
            for line in parser.finish() {
                any_line = true;
                if let Some(k) = self.handle(run, &frame, app.as_deref(), line.raw, line.result).await {
                    return k;
                }
                if run.finished.is_some() {
                    return OutcomeKind::Done;
                }
            }
            if !any_line {
                let said = parser.prose.join(" ");
                if !said.is_empty() {
                    run.emit(Event::Say { text: said.chars().take(400).collect() });
                }
            }
            // Dry-run and Guide: the screen does not change, one turn is the plan.
            if !self.settings.mode.acts() {
                return OutcomeKind::Planned;
            }
            // Wait for the screen to settle, then look again.
            let before = frame.clone();
            frame = self.settle(&before, run.acted_this_turn, run.cancel).await.unwrap_or(before);
        }
    }

    /// Lines from an instant command or a routine.
    async fn run_fixed(&self, run: &mut Run<'_>, frame: &Frame, lines: &[String]) -> OutcomeKind {
        let app = self.screen.front_app();
        for l in lines {
            let parsed = crate::grammar::parse_line(l).and_then(|c| c.ok_or(ParseError::Args { verb: l.clone(), need: "a command" }));
            if let Some(k) = self.handle(run, frame, app.as_deref(), l.clone(), parsed).await {
                return k;
            }
            if run.finished.is_some() {
                return OutcomeKind::Done;
            }
        }
        if self.settings.mode.acts() {
            OutcomeKind::Done
        } else {
            OutcomeKind::Planned
        }
    }

    /// Handle one line. `Some(kind)` ends the task.
    async fn handle(
        &self,
        run: &mut Run<'_>,
        frame: &Frame,
        app: Option<&str>,
        raw: String,
        parsed: Result<Command, ParseError>,
    ) -> Option<OutcomeKind> {
        let mut cmd = match parsed {
            Ok(c) => c,
            Err(e) => {
                run.emit(Event::Invalid { raw: raw.clone(), error: e.to_string() });
                run.history.push(format!("{raw}  → invalid: {e}"));
                return None;
            }
        };
        // `scroll down` without coordinates: at the pointer, else the centre.
        if let Command::Scroll { x, y, .. } = &mut cmd {
            if *x < 0 || *y < 0 {
                let (px, py) = self
                    .screen
                    .pointer()
                    .map(|(sx, sy)| frame.from_screen(sx, sy))
                    .filter(|(a, b)| frame.contains(*a, *b))
                    .unwrap_or((frame.width as i32 / 2, frame.height as i32 / 2));
                *x = px;
                *y = py;
            }
        }
        // `primary` is ⌘ on macOS and Ctrl elsewhere.
        if let Command::Press { keys } = &mut cmd {
            for k in keys.iter_mut() {
                if k == "primary" {
                    *k = self.settings.platform.primary().to_string();
                }
            }
        }
        if let Command::Hold { key } | Command::Release { key } = &mut cmd {
            if key == "primary" {
                *key = self.settings.platform.primary().to_string();
            }
        }
        let raw = cmd.to_line();
        let screen_pt = cmd.target().map(|(x, y)| frame.to_screen(x, y));
        run.emit(Event::Line { raw: raw.clone(), verb: cmd.verb().into(), label: cmd.label().map(str::to_string), screen: screen_pt });

        if let Some((x, y)) = cmd.target() {
            if (cmd.is_mutating() || matches!(cmd, Command::Move { .. })) && !frame.contains(x, y) {
                let reason = format!("{x},{y} is outside the {}x{} screenshot / fuera de la captura", frame.width, frame.height);
                run.emit(Event::Refused { raw: raw.clone(), reason: reason.clone() });
                run.history.push(format!("{raw}  → refused: {reason}"));
                return None;
            }
        }

        match &cmd {
            Command::Done { summary } => {
                run.finished = Some((if self.settings.mode.acts() { OutcomeKind::Done } else { OutcomeKind::Planned }, summary.clone()));
                return None;
            }
            Command::Say { text } => {
                run.emit(Event::Say { text: text.clone() });
                run.history.push(raw);
                return None;
            }
            Command::Note { text } => {
                run.emit(Event::Note { text: text.clone() });
                run.notes.push(text.clone());
                return None;
            }
            Command::Confirm { reason } => {
                run.announced = Some(reason.clone());
                return None;
            }
            Command::Wait { ms } => {
                if self.settings.mode.acts() {
                    tokio::select! {
                        _ = tokio::time::sleep(Duration::from_millis(*ms)) => {},
                        _ = run.cancel.cancelled() => return Some(OutcomeKind::Stopped),
                    }
                }
                return None;
            }
            c if c.is_ink() => {
                run.emit(Event::Ink { raw: raw.clone(), screen: screen_pt });
                return None;
            }
            _ => {}
        }

        // Acting commands (and pointer moves).
        if run.actions >= self.settings.max_actions {
            run.emit(Event::Refused { raw, reason: "action budget used up / presupuesto de acciones agotado".into() });
            return Some(OutcomeKind::StepLimit);
        }
        let announced = if cmd.is_mutating() { run.announced.take() } else { None };
        let verdict = self.gate.assess(
            &cmd,
            &GateContext { mode: self.settings.mode, task: run.task, app, announced: announced.as_deref() },
        );
        match verdict {
            Verdict::Allow => {}
            Verdict::Deny(reason) => {
                run.emit(Event::Refused { raw: raw.clone(), reason: reason.clone() });
                run.journal.push(Record::new("refused").text(&raw).field("reason", &reason));
                run.history.push(format!("{raw}  → refused by the safety gate: {reason}"));
                if self.settings.mode == Mode::Guide {
                    return None;
                }
                return Some(OutcomeKind::Refused);
            }
            Verdict::Confirm(reason) => {
                if self.settings.mode.acts() {
                    let req = ConfirmRequest {
                        id: CONFIRM_IDS.fetch_add(1, Ordering::Relaxed),
                        line: raw.clone(),
                        reason: reason.clone(),
                        timeout_s: self.settings.confirm_timeout.as_secs(),
                        screen: screen_pt,
                    };
                    run.emit(Event::AskConfirm { request: req.clone() });
                    let id = req.id;
                    let yes = tokio::select! {
                        r = tokio::time::timeout(self.settings.confirm_timeout, self.confirmer.confirm(req)) => r.unwrap_or(false),
                        _ = run.cancel.cancelled() => return Some(OutcomeKind::Stopped),
                    };
                    run.emit(Event::Confirmed { id, yes });
                    run.journal.push(Record::new("confirm").text(&raw).field("yes", if yes { "yes" } else { "no" }));
                    if !yes {
                        run.history.push(format!("{raw}  → the user said no"));
                        return Some(OutcomeKind::Declined);
                    }
                } else {
                    run.emit(Event::Note { text: format!("would ask first / pediría confirmación: {reason}") });
                }
            }
        }

        run.actions += 1;
        if !self.settings.mode.acts() {
            run.emit(Event::Shown { raw: raw.clone() });
            run.executed.push(raw.clone());
            run.history.push(format!("{raw}  → shown (dry-run)"));
            return None;
        }
        let t = Instant::now();
        let res = tokio::select! {
            r = self.executor.execute(&cmd, frame, self.settings.mode) => r,
            _ = run.cancel.cancelled() => return Some(OutcomeKind::Stopped),
        };
        let ms = t.elapsed().as_millis() as u64;
        match res {
            Ok(()) => {
                run.acted_this_turn = true;
                run.emit(Event::Executed { raw: raw.clone(), ms });
                run.journal.push(Record::new("executed").text(&raw).ms(ms));
                run.executed.push(raw.clone());
                run.history.push(format!("{raw}  → ok"));
                None
            }
            Err(e) => {
                let msg = e.to_string();
                run.emit(Event::Refused { raw: raw.clone(), reason: msg.clone() });
                run.journal.push(Record::new("failed").text(&raw).field("error", &msg));
                run.history.push(format!("{raw}  → failed: {msg}"));
                None
            }
        }
    }

    /// Poll until the screen differs from `before` (or the settle time passes).
    async fn settle(&self, before: &Frame, acted: bool, cancel: &CancellationToken) -> Option<Frame> {
        let deadline = Instant::now() + if acted { self.settings.settle } else { Duration::from_millis(200) };
        let mut last = None;
        loop {
            if cancel.is_cancelled() {
                return last;
            }
            tokio::time::sleep(Duration::from_millis(120)).await;
            if let Ok(f) = self.screen.capture().await {
                let changed = f.changed_from(before);
                last = Some(f);
                if changed {
                    // Give animations a moment, then take the final picture.
                    tokio::time::sleep(Duration::from_millis(150)).await;
                    return self.screen.capture().await.ok().or(last);
                }
            }
            if Instant::now() >= deadline {
                return last;
            }
        }
    }

    fn instant_context(&self, frame: &Frame) -> InstantContext {
        let mut ctx = InstantContext::new(frame.width as i32, frame.height as i32, self.settings.platform);
        ctx.pointer = self
            .screen
            .pointer()
            .map(|(x, y)| frame.from_screen(x, y))
            .filter(|(x, y)| frame.contains(*x, *y));
        ctx.app = self.screen.front_app().map(|a| a.to_lowercase());
        ctx.last_scroll = *self.last_scroll.lock().unwrap();
        ctx
    }

    fn routine_lines(&self, task: &str) -> Option<Vec<String>> {
        let book = self.routines.as_ref()?.lock().ok()?;
        book.matching(task).map(|r| r.lines.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::frame::{demo_desktop, Frame};
    use crate::providers::DemoPlanner;
    use crate::safety::GateConfig;

    struct FakeScreen;
    #[async_trait]
    impl Screen for FakeScreen {
        async fn capture(&self) -> anyhow::Result<Frame> {
            Frame::from_rgba(demo_desktop(1280, 800, ""), 1280, 800, (0, 0), 1280)
        }
    }

    #[derive(Default)]
    struct Recorder(Mutex<Vec<String>>);
    #[async_trait]
    impl Executor for Recorder {
        async fn execute(&self, cmd: &Command, _: &Frame, _: Mode) -> anyhow::Result<()> {
            self.0.lock().unwrap().push(cmd.to_line());
            Ok(())
        }
    }

    fn brain(mode: Mode, exec: Arc<Recorder>, confirmer: Arc<dyn Confirmer>) -> Brain {
        let settings = BrainSettings { mode, settle: Duration::from_millis(10), ..Default::default() };
        Brain::new(Arc::new(DemoPlanner::default()), Arc::new(FakeScreen), exec, confirmer, Gate::new(GateConfig::default()), settings)
    }

    async fn go(b: &Brain, task: &str) -> (Outcome, Vec<Event>) {
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        let out = b.run(task, &tx, CancellationToken::new()).await;
        drop(tx);
        let mut evs = Vec::new();
        while let Some(e) = rx.recv().await {
            evs.push(e);
        }
        (out, evs)
    }

    #[tokio::test]
    async fn demo_drive_runs_to_done() {
        let rec = Arc::new(Recorder::default());
        let b = brain(Mode::Drive, rec.clone(), Arc::new(DenyAll));
        let (out, evs) = go(&b, "search for Jev").await;
        assert_eq!(out.kind, OutcomeKind::Done, "{evs:?}");
        assert_eq!(out.summary, "Searched for Jev.");
        let done = rec.0.lock().unwrap().clone();
        assert!(done.iter().any(|l| l == "type \"Jev\""), "{done:?}");
        assert!(done.iter().any(|l| l.starts_with("click") && l.contains("\"Search\"")));
    }

    #[tokio::test]
    async fn dry_run_posts_nothing() {
        let rec = Arc::new(Recorder::default());
        let b = brain(Mode::DryRun, rec.clone(), Arc::new(DenyAll));
        let (out, evs) = go(&b, "busca Jev").await;
        assert_eq!(out.kind, OutcomeKind::Planned);
        assert!(rec.0.lock().unwrap().is_empty());
        assert!(evs.iter().any(|e| matches!(e, Event::Shown { .. })));
    }

    #[tokio::test]
    async fn instant_command_skips_the_model() {
        let rec = Arc::new(Recorder::default());
        let b = brain(Mode::Drive, rec.clone(), Arc::new(DenyAll));
        let (out, evs) = go(&b, "baja un poco").await;
        assert_eq!(out.kind, OutcomeKind::Done);
        assert!(evs.iter().any(|e| matches!(e, Event::Instant { .. })));
        assert!(!evs.iter().any(|e| matches!(e, Event::Thinking { .. })));
        assert_eq!(rec.0.lock().unwrap().clone(), vec!["scroll 640 400 0 120"]);
    }

    #[tokio::test]
    async fn declined_confirmation_stops() {
        let rec = Arc::new(Recorder::default());
        let b = brain(Mode::Drive, rec.clone(), Arc::new(DenyAll));
        let (out, _) = go(&b, "press ctrl+w").await;
        assert_eq!(out.kind, OutcomeKind::Declined);
        assert!(rec.0.lock().unwrap().is_empty());
        let b = brain(Mode::Drive, rec.clone(), Arc::new(AllowAll));
        let (out, _) = go(&b, "press ctrl+w").await;
        assert_eq!(out.kind, OutcomeKind::Done);
        assert_eq!(rec.0.lock().unwrap().clone(), vec!["press ctrl+w"]);
    }

    #[tokio::test]
    async fn guide_mode_only_draws() {
        let rec = Arc::new(Recorder::default());
        let b = brain(Mode::Guide, rec.clone(), Arc::new(DenyAll));
        let (out, evs) = go(&b, "how do I search?").await;
        assert_eq!(out.kind, OutcomeKind::Planned);
        assert!(rec.0.lock().unwrap().is_empty());
        assert!(evs.iter().any(|e| matches!(e, Event::Ink { .. })));
        assert!(evs.iter().any(|e| matches!(e, Event::Say { .. })));
    }

    #[tokio::test]
    async fn cancel_stops() {
        let rec = Arc::new(Recorder::default());
        let b = brain(Mode::Drive, rec, Arc::new(DenyAll));
        let (tx, _rx) = tokio::sync::mpsc::unbounded_channel();
        let c = CancellationToken::new();
        c.cancel();
        let out = b.run("search for Jev", &tx, c).await;
        assert_eq!(out.kind, OutcomeKind::Stopped);
    }
}
