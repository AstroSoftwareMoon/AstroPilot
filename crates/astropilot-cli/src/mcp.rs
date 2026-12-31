//! `astropilot mcp`: Model Context Protocol over stdio, so other agents
//! (Claude Code, Codex, Cursor…) can watch the screen and act through the
//! same safety gate. Confirmations cannot be answered over MCP, so anything
//! that would ask first is refused ("no answer means no").

use astropilot_core::brain::DenyAll;
use astropilot_core::config::{self, Config};
use astropilot_core::instant::{match_instant, InstantContext};
use astropilot_core::providers::{self, Credentials};
use astropilot_core::routines::RoutineBook;
use astropilot_core::safety::Gate;
use astropilot_core::{Brain, BrainSettings, Event, Executor, Lang, Mode, Platform, Screen};
use astropilot_os::{DemoExecutor, DemoScreen, DesktopExecutor, DesktopScreen};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio_util::sync::CancellationToken;

#[derive(Default, Clone, serde::Serialize)]
struct TaskStatus {
    id: u64,
    text: String,
    state: String,
    summary: String,
    log: Vec<String>,
}

struct Server {
    cfg: Config,
    lang: Lang,
    mode: Mutex<Mode>,
    screen: Arc<dyn Screen>,
    executor: Mutex<Option<Arc<dyn Executor>>>,
    fake: bool,
    controls: Option<Arc<astropilot_os::Controls>>,
    tasks: Arc<Mutex<BTreeMap<u64, TaskStatus>>>,
    current: Mutex<Option<CancellationToken>>,
    next_id: Mutex<u64>,
}

fn tools() -> Value {
    json!([
        {"name": "astropilot_observe", "description": "Latest screen frame (JPEG), the controls in the window in front, its app and the mode.",
         "inputSchema": {"type": "object", "properties": {}}},
        {"name": "astropilot_run_task", "description": "Start a task in plain English or Spanish (\"search for Jev\", \"baja un poco\"). Returns a task id. Runs in the current mode (dry-run by default).",
         "inputSchema": {"type": "object", "properties": {"text": {"type": "string"}, "provider": {"type": "string", "description": "vendor:model, optional"}}, "required": ["text"]}},
        {"name": "astropilot_task_status", "description": "State and log of one task.",
         "inputSchema": {"type": "object", "properties": {"id": {"type": "integer"}}, "required": ["id"]}},
        {"name": "astropilot_tasks", "description": "List tasks.", "inputSchema": {"type": "object", "properties": {}}},
        {"name": "astropilot_act", "description": "Run command lines (press [button \"Search\"], type [textfield \"To\"] \"Ana\", click X Y \"label\", type \"text\", press cmd+t, scroll X Y 0 240, open \"Safari\" …) through the safety gate. Coordinates are pixels of the frame from astropilot_observe.",
         "inputSchema": {"type": "object", "properties": {"lines": {"type": "string", "description": "one command per line"}, "intent": {"type": "string", "description": "what these lines are for"}}, "required": ["lines"]}},
        {"name": "astropilot_instant", "description": "How a phrase is understood as an instant command (no model), without running it.",
         "inputSchema": {"type": "object", "properties": {"text": {"type": "string"}}, "required": ["text"]}},
        {"name": "astropilot_stop", "description": "Stop the running task.", "inputSchema": {"type": "object", "properties": {}}},
        {"name": "astropilot_set_mode", "description": "dry-run, background, drive (only if allowed in the config) or guide.",
         "inputSchema": {"type": "object", "properties": {"mode": {"type": "string"}}, "required": ["mode"]}}
    ])
}

fn text(s: impl Into<String>) -> Value {
    json!({"content": [{"type": "text", "text": s.into()}]})
}

fn error(s: impl Into<String>) -> Value {
    json!({"content": [{"type": "text", "text": s.into()}], "isError": true})
}

impl Server {
    fn executor(&self) -> anyhow::Result<Arc<dyn Executor>> {
        let mut g = self.executor.lock().unwrap();
        if let Some(e) = &*g {
            return Ok(e.clone());
        }
        let e: Arc<dyn Executor> = if self.fake {
            Arc::new(DemoExecutor { state: Arc::new(Mutex::new(Default::default())) })
        } else {
            match &self.controls {
                Some(c) => Arc::new(DesktopExecutor::new()?.with_controls(c.clone())),
                None => Arc::new(DesktopExecutor::new()?),
            }
        };
        *g = Some(e.clone());
        Ok(e)
    }

    fn brain(&self, provider: Option<&str>) -> anyhow::Result<Brain> {
        let mode = *self.mode.lock().unwrap();
        let mut creds = Credentials::from_env();
        creds.base_urls.extend(self.cfg.base_urls.clone());
        let provider = provider.unwrap_or(&self.cfg.provider);
        // Another agent cannot agree for you.
        let new: Vec<String> =
            providers::recipients(provider, &self.cfg.fallbacks, &creds).into_iter().filter(|w| !self.cfg.consented.contains(w)).collect();
        anyhow::ensure!(
            self.fake || new.is_empty(),
            "the user has not agreed to send the screen to {}: they can do it once with `astropilot run` or in the app",
            new.join(", ")
        );
        let planner = providers::build_chain(provider, &self.cfg.fallbacks, &creds)?;
        let exec: Arc<dyn Executor> =
            if mode.acts() { self.executor()? } else { Arc::new(DemoExecutor { state: Arc::new(Mutex::new(Default::default())) }) };
        let settings = BrainSettings {
            mode,
            lang: self.lang,
            max_steps: self.cfg.max_steps,
            max_actions: self.cfg.max_actions,
            instant: self.cfg.instant_commands,
            ..Default::default()
        };
        let mut b = Brain::new(planner, self.screen.clone(), exec, Arc::new(DenyAll), Gate::new(self.cfg.gate()), settings);
        b.routines = Some(Arc::new(Mutex::new(RoutineBook::load(&config::routines_path()))));
        if self.cfg.keep_logs {
            b.journal_dir = Some(config::runs_dir());
        }
        Ok(b)
    }

    fn start(self: &Arc<Self>, task: String, lines: Option<Vec<String>>, provider: Option<String>) -> anyhow::Result<u64> {
        if let Some(c) = self.current.lock().unwrap().take() {
            c.cancel();
        }
        let brain = self.brain(provider.as_deref())?;
        let id = {
            let mut n = self.next_id.lock().unwrap();
            *n += 1;
            *n
        };
        let cancel = CancellationToken::new();
        *self.current.lock().unwrap() = Some(cancel.clone());
        self.tasks.lock().unwrap().insert(id, TaskStatus { id, text: task.clone(), state: "running".into(), ..Default::default() });
        let tasks = self.tasks.clone();
        tokio::spawn(async move {
            let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<Event>();
            let t2 = tasks.clone();
            let collector = tokio::spawn(async move {
                while let Some(ev) = rx.recv().await {
                    let line = match &ev {
                        Event::Executed { raw, .. } => Some(format!("ran: {raw}")),
                        Event::Shown { raw } => Some(format!("dry-run: {raw}")),
                        Event::Refused { raw, reason } => Some(format!("refused: {raw} ({reason})")),
                        Event::AskConfirm { request } => {
                            Some(format!("needs a yes from the user, refused over MCP: {} ({})", request.line, request.reason))
                        }
                        Event::Say { text } => Some(format!("say: {text}")),
                        Event::Error { message } => Some(format!("error: {message}")),
                        Event::Invalid { raw, error } => Some(format!("invalid: {raw} ({error})")),
                        _ => None,
                    };
                    if let Some(l) = line {
                        if let Some(t) = t2.lock().unwrap().get_mut(&id) {
                            t.log.push(l);
                        }
                    }
                }
            });
            let out = match lines {
                Some(l) => brain.run_lines(&task, &l, &tx, cancel).await,
                None => brain.run(&task, &tx, cancel).await,
            };
            drop(tx);
            let _ = collector.await;
            if let Some(t) = tasks.lock().unwrap().get_mut(&id) {
                t.state = format!("{:?}", out.kind).to_lowercase();
                t.summary = out.summary;
            }
        });
        Ok(id)
    }

    async fn call(self: &Arc<Self>, name: &str, args: &Value) -> Value {
        let s = |k: &str| args.get(k).and_then(Value::as_str).map(str::to_string);
        match name {
            "astropilot_observe" => match self.screen.capture().await {
                Ok(f) => {
                    let list = astropilot_core::elements::listing(&self.screen.elements().await, |x, y| f.from_screen(x, y));
                    json!({"content": [
                        {"type": "image", "data": f.base64(), "mimeType": "image/jpeg"},
                        {"type": "text", "text": format!(
                            "frame {}x{} · app: {} · mode: {}\ncontrols (act on them with press [role \"name\"] or type [role \"name\"] \"text\"):\n{list}",
                            f.width, f.height, self.screen.front_app().unwrap_or_else(|| "?".into()), self.mode.lock().unwrap()
                        )}
                    ]})
                }
                Err(e) => error(e.to_string()),
            },
            "astropilot_run_task" => match s("text") {
                Some(t) => match self.start(t, None, s("provider")) {
                    Ok(id) => text(json!({"id": id, "mode": self.mode.lock().unwrap().as_str()}).to_string()),
                    Err(e) => error(e.to_string()),
                },
                None => error("text is required"),
            },
            "astropilot_act" => match s("lines") {
                Some(l) => {
                    let lines: Vec<String> = l.lines().map(str::to_string).filter(|x| !x.trim().is_empty()).collect();
                    let intent = s("intent").unwrap_or_else(|| "lines from another agent".into());
                    match self.start(intent, Some(lines), None) {
                        Ok(id) => {
                            // Short line lists usually finish fast: wait a little for the result.
                            for _ in 0..40 {
                                tokio::time::sleep(std::time::Duration::from_millis(50)).await;
                                if self.tasks.lock().unwrap().get(&id).map(|t| t.state != "running").unwrap_or(true) {
                                    break;
                                }
                            }
                            let st = self.tasks.lock().unwrap().get(&id).cloned().unwrap_or_default();
                            text(serde_json::to_string_pretty(&st).unwrap_or_default())
                        }
                        Err(e) => error(e.to_string()),
                    }
                }
                None => error("lines is required"),
            },
            "astropilot_task_status" => {
                let id = args.get("id").and_then(Value::as_u64).unwrap_or(0);
                match self.tasks.lock().unwrap().get(&id) {
                    Some(t) => text(serde_json::to_string_pretty(t).unwrap_or_default()),
                    None => error(format!("no task {id}")),
                }
            }
            "astropilot_tasks" => {
                let list: Vec<TaskStatus> = self.tasks.lock().unwrap().values().cloned().collect();
                text(serde_json::to_string_pretty(&list).unwrap_or_default())
            }
            "astropilot_instant" => {
                let t = s("text").unwrap_or_default();
                let ctx = InstantContext::new(1280, 800, Platform::current());
                match match_instant(&t, &ctx) {
                    Some(m) => text(format!("{}: {}", m.kind, m.lines.join(" | "))),
                    None => text("not an instant command; a task would go to the model"),
                }
            }
            "astropilot_stop" => {
                if let Some(c) = self.current.lock().unwrap().take() {
                    c.cancel();
                    text("stopped")
                } else {
                    text("nothing running")
                }
            }
            "astropilot_set_mode" => match s("mode").map(|m| m.parse::<Mode>()) {
                Some(Ok(m)) => {
                    if m == Mode::Drive && !self.cfg.allow_drive {
                        return error("Drive mode is not allowed: set allow_drive = true in the config first");
                    }
                    if self.current.lock().unwrap().is_some() && self.tasks.lock().unwrap().values().any(|t| t.state == "running") {
                        return error("a task is running; stop it first");
                    }
                    *self.mode.lock().unwrap() = m;
                    text(format!("mode: {m}"))
                }
                Some(Err(e)) => error(e),
                None => error("mode is required"),
            },
            other => error(format!("unknown tool {other}")),
        }
    }
}

pub async fn serve(cfg: Config, lang: Lang) -> anyhow::Result<()> {
    let fake = std::env::var_os("ASTROPILOT_MCP_FAKE").is_some() || astropilot_os::displays().map(|d| d.is_empty()).unwrap_or(true);
    let mut controls = None;
    let screen: Arc<dyn Screen> = if fake {
        Arc::new(DemoScreen::new(Arc::new(Mutex::new(Default::default()))))
    } else {
        let s = DesktopScreen::new(cfg.display, cfg.frame_width);
        controls = Some(s.controls());
        Arc::new(s)
    };
    let mode = if cfg.mode == Mode::Drive && !cfg.allow_drive { Mode::DryRun } else { cfg.mode };
    let server = Arc::new(Server {
        cfg,
        lang,
        mode: Mutex::new(mode),
        screen,
        executor: Mutex::new(None),
        fake,
        controls,
        tasks: Default::default(),
        current: Mutex::new(None),
        next_id: Mutex::new(0),
    });
    let mut stdin = BufReader::new(tokio::io::stdin()).lines();
    let mut stdout = tokio::io::stdout();
    while let Some(line) = stdin.next_line().await? {
        let Ok(msg) = serde_json::from_str::<Value>(&line) else { continue };
        let Some(id) = msg.get("id").cloned() else { continue }; // notification
        let method = msg.get("method").and_then(Value::as_str).unwrap_or("");
        let params = msg.get("params").cloned().unwrap_or(Value::Null);
        let result = match method {
            "initialize" => Ok(json!({
                "protocolVersion": params.get("protocolVersion").and_then(Value::as_str).unwrap_or("2025-06-18"),
                "capabilities": {"tools": {"listChanged": false}},
                "serverInfo": {"name": "astropilot", "title": "AstroPilot", "version": astropilot_core::VERSION},
                "instructions": "AstroPilot sees the screen and acts through a safety gate. Use astropilot_observe, then astropilot_act or astropilot_run_task. Anything that sends, deletes, pays or enters credentials is refused over MCP."
            })),
            "ping" => Ok(json!({})),
            "tools/list" => Ok(json!({"tools": tools()})),
            "tools/call" => {
                let name = params.get("name").and_then(Value::as_str).unwrap_or("");
                let args = params.get("arguments").cloned().unwrap_or(json!({}));
                Ok(server.call(name, &args).await)
            }
            _ => Err(json!({"code": -32601, "message": format!("method not found: {method}")})),
        };
        let reply = match result {
            Ok(r) => json!({"jsonrpc": "2.0", "id": id, "result": r}),
            Err(e) => json!({"jsonrpc": "2.0", "id": id, "error": e}),
        };
        stdout.write_all(format!("{reply}\n").as_bytes()).await?;
        stdout.flush().await?;
    }
    Ok(())
}
