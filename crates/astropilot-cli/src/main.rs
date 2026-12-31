//! `astropilot` — the command line of AstroPilot.

mod mcp;
mod notice;
mod ui;

use anyhow::Context;
use astropilot_core::brain::{AllowAll, DenyAll};
use astropilot_core::config::{self, Config};
use astropilot_core::instant::{match_instant, InstantContext};
use astropilot_core::providers::{self, Credentials, ProviderSpec, VENDORS};
use astropilot_core::routines::RoutineBook;
use astropilot_core::safety::Gate;
use astropilot_core::{journal, update, Brain, BrainSettings, Confirmer, Lang, Mode, Platform};
use astropilot_os::{DemoExecutor, DemoScreen, DesktopExecutor, DesktopScreen, WatchEvent, Watchdog, Window};
use clap::{Parser, Subcommand};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio_util::sync::CancellationToken;

#[derive(Parser)]
#[command(
    name = "astropilot",
    version,
    about = "AstroPilot — talk or type, it clicks. Voice & screen agent made in Rust.\nAstroPilot — habla o escribe, y hace clic. Agente de voz y pantalla hecho en Rust."
)]
struct Cli {
    /// Language of messages: en, es (default: from the system).
    #[arg(long, global = true, env = "ASTROPILOT_LANG")]
    lang: Option<String>,
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Do a task: `astropilot run "search for Jev"` (dry-run unless --live).
    Run {
        /// What to do. / Qué hacer.
        text: Vec<String>,
        /// Planner, `vendor:model` (see `astropilot models`).
        #[arg(long, short)]
        provider: Option<String>,
        /// Extra models tried in order if the planner fails.
        #[arg(long = "fallback")]
        fallbacks: Vec<String>,
        /// dry-run, background, drive or guide.
        #[arg(long, short)]
        mode: Option<Mode>,
        /// Act for real (same as --mode drive). Asks once before starting.
        #[arg(long)]
        live: bool,
        /// Use a simulated desktop: nothing is captured or posted.
        #[arg(long)]
        fake: bool,
        /// Answer yes to every confirmation (dangerous; only with --fake or in tests).
        #[arg(long)]
        yes: bool,
        /// Accept sending the screen to the model's provider without asking.
        #[arg(long)]
        share: bool,
        /// Seconds to switch to the app to work in before acting.
        #[arg(long)]
        delay: Option<u64>,
        /// Talk instead of typing: records until you press Enter.
        #[arg(long)]
        voice: bool,
        /// Transcribe this audio file and use it as the task.
        #[arg(long)]
        voice_file: Option<std::path::PathBuf>,
        #[arg(long)]
        max_steps: Option<u32>,
        /// Display to capture (0 = primary).
        #[arg(long)]
        display: Option<usize>,
    },
    /// List the controls AstroPilot can name in the window in front.
    Look {
        /// Seconds to switch to that window first.
        #[arg(long, default_value_t = 3)]
        delay: u64,
    },
    /// Offline demo on a simulated desktop. No key, no network.
    Demo {
        /// Task for the demo model.
        #[arg(default_value = "search for Jev")]
        text: Vec<String>,
        #[arg(long, short, default_value = "drive")]
        mode: Mode,
    },
    /// What is missing and how to fix it, in plain words.
    Doctor {
        /// Send a tiny request to the configured model.
        #[arg(long)]
        ping: bool,
    },
    /// Serve MCP over stdio so other agents (Claude Code, Codex, Cursor) can use AstroPilot.
    Mcp,
    /// Show how an instant command is understood, without running it.
    Instant { text: Vec<String> },
    /// List provider strings and the keys they read.
    Models,
    /// Timing table of a run (the newest by default).
    Replay { path: Option<std::path::PathBuf> },
    /// Check GitHub for a newer version.
    Update {
        #[arg(long)]
        prerelease: bool,
    },
    /// Saved routines: replay a task with no model.
    Routines {
        #[command(subcommand)]
        action: Option<RoutineCmd>,
    },
    /// Where the config file is, and what it holds.
    Config,
}

#[derive(Subcommand)]
enum RoutineCmd {
    List,
    /// `astropilot routines add "morning" --line 'open "Mail"' --line 'press cmd+1' --trigger "buenos días"`
    Add {
        name: String,
        #[arg(long = "line", required = true)]
        lines: Vec<String>,
        #[arg(long = "trigger")]
        triggers: Vec<String>,
    },
    Remove {
        name: String,
    },
}

/// Answers confirmations on the terminal. No answer before the timeout means no.
struct TerminalConfirmer {
    lang: Lang,
    /// Answering means touching the keyboard: that is not taking over.
    takeover: Arc<std::sync::atomic::AtomicBool>,
}

#[async_trait::async_trait]
impl Confirmer for TerminalConfirmer {
    async fn confirm(&self, req: astropilot_core::ConfirmRequest) -> bool {
        let l = self.lang;
        eprintln!("  {} [y/N] ({}s) ", l.t("Allow it?", "¿Lo permites?"), req.timeout_s);
        let watching = self.takeover.swap(false, std::sync::atomic::Ordering::Relaxed);
        let window = Window::in_front();
        let answer = tokio::task::spawn_blocking(|| {
            let mut s = String::new();
            std::io::stdin().read_line(&mut s).ok();
            s
        })
        .await
        .unwrap_or_default();
        // Back to the app: the next keystrokes are for it, not for the terminal.
        if let Some(w) = window {
            w.focus();
            tokio::time::sleep(Duration::from_millis(250)).await;
        }
        self.takeover.store(watching, std::sync::atomic::Ordering::Relaxed);
        matches!(answer.trim().to_lowercase().as_str(), "y" | "yes" | "s" | "si" | "sí")
    }
}

#[derive(Default)]
struct RunFlags {
    fake: bool,
    yes: bool,
    share: bool,
    delay: Option<u64>,
    max_steps: Option<u32>,
    display: usize,
}

async fn countdown(seconds: u64, lang: Lang) {
    if seconds > 0 {
        eprintln!(
            "{}",
            ui::amber(&format!("{} {seconds} s…", lang.t("Switch to the app to work in:", "Cambia a la app en la que trabajar:")))
        );
        tokio::time::sleep(Duration::from_secs(seconds)).await;
    }
}

/// Ask once per provider, and remember the yes.
fn agree_to_share(cfg: &Config, lang: Lang, to: &[String]) -> anyhow::Result<bool> {
    let new: Vec<String> = to.iter().filter(|w| !cfg.consented.contains(w)).cloned().collect();
    if new.is_empty() {
        return Ok(true);
    }
    let who = new.join(", ");
    eprintln!(
        "{} {}",
        ui::amber("!"),
        match lang {
            Lang::En => format!("While a task runs, AstroPilot sends your screen, the names and contents of the controls on it (never password fields) and your request to {who}."),
            Lang::Es => format!("Mientras dura una tarea, AstroPilot envía tu pantalla, los nombres y contenidos de sus controles (nunca los campos de contraseña) y tu petición a {who}."),
        }
    );
    if !atty_stdin() {
        anyhow::bail!("{}", lang.t("add --share to accept this", "añade --share para aceptarlo"));
    }
    eprintln!("{}", lang.t("Agree? [y/N]", "¿De acuerdo? [s/N]"));
    let mut s = String::new();
    std::io::stdin().read_line(&mut s)?;
    let yes = matches!(s.trim().to_lowercase().as_str(), "y" | "yes" | "s" | "si" | "sí");
    if yes {
        let mut c = cfg.clone();
        c.consented.extend(new);
        c.save()?;
    }
    Ok(yes)
}

/// Record until Enter, then turn it into text.
async fn listen(cfg: &Config, lang: Lang, creds: &Credentials) -> anyhow::Result<String> {
    let spec = astropilot_core::stt::SttSpec::parse(&cfg.stt, creds)?;
    let rec = astropilot_os::Recorder::start()?;
    eprintln!("{}", ui::cyan(lang.t("● Listening… press Enter when done.", "● Escuchando… pulsa Intro al terminar.")));
    tokio::task::spawn_blocking(|| std::io::stdin().read_line(&mut String::new())).await??;
    let clip = rec.finish();
    anyhow::ensure!(
        clip.peak > 0.005,
        "{}",
        lang.t("the microphone is silent: is it muted or not allowed?", "el micrófono no capta nada: ¿está silenciado o sin permiso?")
    );
    let text = astropilot_core::stt::transcribe(&spec, creds, clip.wav, "audio/wav", Some(&cfg.stt_language)).await?;
    eprintln!("{} {text}", ui::dim(lang.t("heard:", "entendido:")));
    Ok(text)
}

fn lang_of(cli_lang: &Option<String>, cfg: &Config) -> Lang {
    cli_lang.as_deref().and_then(Lang::parse).unwrap_or_else(|| cfg.lang())
}

#[tokio::main]
async fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::try_from_env("ASTROPILOT_LOG").unwrap_or_else(|_| "warn,enigo=error".into()))
        .with_writer(std::io::stderr)
        .init();
    astropilot_os::use_real_pixels();
    let cli = Cli::parse();
    let cfg = Config::load();
    let lang = lang_of(&cli.lang, &cfg);
    let code = match real_main(cli, cfg, lang).await {
        Ok(c) => c,
        Err(e) => {
            eprintln!("{} {}", ui::red(lang.t("error:", "error:")), ui::loc(&format!("{e:#}"), lang));
            1
        }
    };
    std::process::exit(code);
}

async fn real_main(cli: Cli, cfg: Config, lang: Lang) -> anyhow::Result<i32> {
    match cli.cmd {
        Cmd::Run { text, provider, fallbacks, mode, live, fake, yes, share, delay, voice, voice_file, max_steps, display } => {
            let mut task = text.join(" ");
            let mut creds = Credentials::from_env();
            creds.base_urls.extend(cfg.base_urls.clone());
            if voice {
                task = listen(&cfg, lang, &creds).await?;
            } else if let Some(path) = voice_file {
                let audio = std::fs::read(&path).with_context(|| path.display().to_string())?;
                let spec = astropilot_core::stt::SttSpec::parse(&cfg.stt, &creds)?;
                let mime = if path.extension().map(|e| e == "wav").unwrap_or(false) { "audio/wav" } else { "audio/webm" };
                task = astropilot_core::stt::transcribe(&spec, &creds, audio, mime, Some(&cfg.stt_language)).await?;
                eprintln!("{} {task}", ui::dim(lang.t("heard:", "entendido:")));
            }
            anyhow::ensure!(
                !task.trim().is_empty(),
                "{}",
                lang.t("say what to do: astropilot run \"scroll down\"", "di qué hacer: astropilot run \"baja\"")
            );
            let mode = if live { Mode::Drive } else { mode.unwrap_or(Mode::DryRun) };
            let provider = provider.unwrap_or_else(|| cfg.provider.clone());
            let fallbacks = if fallbacks.is_empty() { cfg.fallbacks.clone() } else { fallbacks };
            let code = run_task(
                &cfg,
                lang,
                &task,
                &provider,
                &fallbacks,
                mode,
                RunFlags { fake, yes, share, delay, max_steps, display: display.unwrap_or(cfg.display) },
                &creds,
            )
            .await?;
            notice::maybe_print(&cfg, lang).await;
            Ok(code)
        }
        Cmd::Demo { text, mode } => {
            let task = text.join(" ");
            let creds = Credentials::default();
            eprintln!(
                "{}",
                ui::dim(lang.t(
                    "Offline demo: a simulated desktop and the scripted Demo model. Nothing is captured, posted or sent.",
                    "Demo sin conexión: un escritorio simulado y el modelo Demo. No se captura, envía ni pulsa nada real."
                ))
            );
            run_task(&cfg, lang, &task, "demo", &[], mode, RunFlags { fake: true, yes: true, ..Default::default() }, &creds).await
        }
        Cmd::Look { delay } => {
            countdown(delay, lang).await;
            let screen = DesktopScreen::new(cfg.display, cfg.frame_width);
            let t = std::time::Instant::now();
            let found = astropilot_core::Screen::elements(&screen).await;
            print!("{}", astropilot_core::elements::listing(&found, |x, y| (x, y)));
            eprintln!(
                "{}",
                ui::dim(&format!(
                    "{}: {} {} · {} ms",
                    astropilot_core::Screen::front_app(&screen).unwrap_or_else(|| "?".into()),
                    found.len(),
                    lang.t("controls", "controles"),
                    t.elapsed().as_millis()
                ))
            );
            Ok(if found.is_empty() { 1 } else { 0 })
        }
        Cmd::Doctor { ping } => doctor(&cfg, lang, ping).await,
        Cmd::Mcp => mcp::serve(cfg, lang).await.map(|_| 0),
        Cmd::Instant { text } => {
            let t = text.join(" ");
            let ctx = InstantContext::new(1280, 800, Platform::current());
            let book = RoutineBook::load(&config::routines_path());
            if let Some(r) = book.matching(&t) {
                println!("{} {}", ui::green(lang.t("routine", "rutina")), r.name);
                for l in &r.lines {
                    println!("  {l}");
                }
            } else {
                match match_instant(&t, &ctx) {
                    Some(m) => {
                        println!("{} ({})", ui::green(lang.t("instant command", "comando instantáneo")), m.kind);
                        for l in m.lines {
                            println!("  {l}");
                        }
                    }
                    None => println!(
                        "{}",
                        lang.t("not an instant command: this goes to the model", "no es un comando instantáneo: va al modelo")
                    ),
                }
            }
            Ok(0)
        }
        Cmd::Models => {
            println!(
                "{:<20} {:<28} {:<26} {}",
                "provider",
                lang.t("default model", "modelo por defecto"),
                lang.t("key", "clave"),
                lang.t("where", "dónde")
            );
            for v in VENDORS {
                println!(
                    "{:<20} {:<28} {:<26} {}",
                    format!("{}:", v.id),
                    v.default_model,
                    v.key_env.unwrap_or("—"),
                    if v.local { lang.t("this computer", "este equipo") } else { v.label }
                );
            }
            println!("\n{}: astropilot run --provider anthropic:claude-haiku-5-5 \"…\"", lang.t("example", "ejemplo"));
            Ok(0)
        }
        Cmd::Replay { path } => {
            let path = match path {
                Some(p) => p,
                None => journal::latest(&config::runs_dir()).context(lang.t("no runs yet", "aún no hay ejecuciones"))?,
            };
            println!("{}", path.display());
            print!("{}", journal::table(&journal::read(&path)?));
            Ok(0)
        }
        Cmd::Update { prerelease } => {
            let client = providers::http_client();
            match update::check(&client, update::CURRENT, prerelease || cfg.include_prereleases).await {
                Ok(Some(r)) => {
                    notice::print_release(&r, lang);
                    Ok(0)
                }
                Ok(None) => {
                    println!("{} {}", ui::green("✓"), lang.t("AstroPilot is up to date", "AstroPilot está actualizado"));
                    println!("  v{}", update::CURRENT);
                    Ok(0)
                }
                Err(e) => {
                    eprintln!("{} {e}", lang.t("could not reach GitHub:", "no se pudo contactar con GitHub:"));
                    Ok(2)
                }
            }
        }
        Cmd::Routines { action } => {
            let path = config::routines_path();
            let mut book = RoutineBook::load(&path);
            match action.unwrap_or(RoutineCmd::List) {
                RoutineCmd::List => {
                    if book.routines.is_empty() {
                        println!(
                            "{}",
                            lang.t(
                                "No routines yet. Save one from the app's History, or with `astropilot routines add`.",
                                "Aún no hay rutinas. Guarda una desde el Historial de la app o con `astropilot routines add`."
                            )
                        );
                    }
                    for r in &book.routines {
                        println!("{} {}", ui::bold(&r.name), ui::dim(&r.triggers.join(", ")));
                        for l in &r.lines {
                            println!("  {l}");
                        }
                    }
                }
                RoutineCmd::Add { name, lines, triggers } => {
                    book.upsert(&name, triggers, &lines)?;
                    book.save()?;
                    println!("{} {name}", ui::green(lang.t("saved", "guardada")));
                }
                RoutineCmd::Remove { name } => {
                    if book.remove(&name) {
                        book.save()?;
                        println!("{} {name}", lang.t("removed", "eliminada"));
                    } else {
                        println!("{} {name}", lang.t("no routine called", "no hay ninguna rutina llamada"));
                        return Ok(1);
                    }
                }
            }
            Ok(0)
        }
        Cmd::Config => {
            let p = config::config_path();
            println!("{}", p.display());
            println!("{}", toml_string(&cfg));
            println!("{} {}", lang.t("data:", "datos:"), config::data_dir().display());
            Ok(0)
        }
    }
}

fn toml_string(cfg: &Config) -> String {
    // Keys never live in the config file, so it is safe to print.
    toml::to_string_pretty(cfg).unwrap_or_default()
}

#[allow(clippy::too_many_arguments)]
async fn run_task(
    cfg: &Config,
    lang: Lang,
    task: &str,
    provider: &str,
    fallbacks: &[String],
    mode: Mode,
    flags: RunFlags,
    creds: &Credentials,
) -> anyhow::Result<i32> {
    let RunFlags { fake, yes, share, delay, max_steps, display } = flags;
    let planner = providers::build_chain(provider, fallbacks, creds)?;
    let mut settings = BrainSettings {
        mode,
        lang,
        max_steps: max_steps.unwrap_or(cfg.max_steps),
        max_actions: cfg.max_actions,
        confirm_timeout: Duration::from_secs(cfg.confirm_timeout_s),
        app_notes: cfg.app_notes.iter().map(|(k, v)| (k.to_lowercase(), v.clone())).collect(),
        instant: cfg.instant_commands,
        ..Default::default()
    };
    if fake {
        settings.settle = Duration::from_millis(200);
    }
    let cancel = CancellationToken::new();
    let takeover: Arc<std::sync::atomic::AtomicBool>;
    let _watchdog;
    let brain = if fake {
        let state = Arc::new(Mutex::new(Default::default()));
        Brain::new(
            planner,
            Arc::new(DemoScreen::new(state.clone())),
            Arc::new(DemoExecutor { state }),
            if yes {
                Arc::new(AllowAll) as Arc<dyn Confirmer>
            } else if atty_stdin() {
                Arc::new(TerminalConfirmer { lang, takeover: Default::default() })
            } else {
                Arc::new(DenyAll)
            },
            Gate::new(cfg.gate()),
            settings,
        )
    } else {
        if yes {
            eprintln!(
                "{}",
                ui::amber(lang.t(
                    "--yes only works with --fake; confirmations will be asked.",
                    "--yes solo funciona con --fake; se pedirán confirmaciones."
                ))
            );
        }
        // Privacy: nothing is captured before you know who gets it.
        if !share && !agree_to_share(cfg, lang, &providers::recipients(provider, fallbacks, creds))? {
            return Ok(1);
        }
        if mode == Mode::Drive && !cfg.allow_drive && !confirm_start(lang)? {
            return Ok(1);
        }
        let screen = DesktopScreen::new(display, cfg.frame_width);
        let exec = DesktopExecutor::new()?.with_controls(screen.controls());
        let c2 = cancel.clone();
        let wd = Watchdog::start(screen.pointer_cell(), exec.last_input.clone(), move |ev| {
            match ev {
                WatchEvent::Stop => eprintln!("\n{}", ui::red("Esc Esc → stop / parar")),
                WatchEvent::TakeOver => eprintln!("\n{}", ui::amber("you took over / has tomado el control")),
            }
            c2.cancel();
        });
        if wd.is_none() && mode.acts() {
            anyhow::bail!(
                "{}",
                lang.t(
                    "cannot listen for Esc twice, so AstroPilot will not act. Run it in a desktop session.",
                    "no se puede escuchar Esc dos veces, así que AstroPilot no actuará. Ejecútalo en una sesión de escritorio."
                )
            );
        }
        // From a terminal, the terminal is in front: time to switch.
        countdown(delay.unwrap_or(if atty_stdin() { 3 } else { 0 }), lang).await;
        takeover = wd.as_ref().map(|w| w.takeover.clone()).unwrap_or_default();
        takeover.store(mode == Mode::Drive, std::sync::atomic::Ordering::Relaxed);
        let confirmer: Arc<dyn Confirmer> = if atty_stdin() { Arc::new(TerminalConfirmer { lang, takeover }) } else { Arc::new(DenyAll) };
        _watchdog = wd;
        let mut b = Brain::new(planner, Arc::new(screen), Arc::new(exec), confirmer, Gate::new(cfg.gate()), settings);
        b.routines = Some(Arc::new(Mutex::new(RoutineBook::load(&config::routines_path()))));
        b
    };
    let mut brain = brain;
    if cfg.keep_logs {
        brain.journal_dir = Some(config::runs_dir());
    }

    let c3 = cancel.clone();
    tokio::spawn(async move {
        if tokio::signal::ctrl_c().await.is_ok() {
            c3.cancel();
        }
    });

    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
    let printer = tokio::spawn(async move {
        while let Some(ev) = rx.recv().await {
            ui::print_event(&ev, lang);
        }
    });
    let outcome = brain.run(task, &tx, cancel).await;
    drop(tx);
    let _ = printer.await;
    Ok(match outcome.kind {
        astropilot_core::OutcomeKind::Done | astropilot_core::OutcomeKind::Planned => 0,
        astropilot_core::OutcomeKind::Stopped | astropilot_core::OutcomeKind::Declined => 130,
        _ => 1,
    })
}

fn atty_stdin() -> bool {
    use std::io::IsTerminal;
    std::io::stdin().is_terminal()
}

fn confirm_start(lang: Lang) -> anyhow::Result<bool> {
    eprintln!(
        "{}",
        ui::amber(lang.t(
            "Drive mode uses your real mouse and keyboard. Esc twice stops it; moving the mouse takes over. Start? [y/N]",
            "El modo Conducir usa tu ratón y teclado reales. Esc dos veces lo detiene; mover el ratón toma el control. ¿Empezar? [s/N]"
        ))
    );
    let mut s = String::new();
    std::io::stdin().read_line(&mut s)?;
    Ok(matches!(s.trim().to_lowercase().as_str(), "y" | "yes" | "s" | "si" | "sí"))
}

async fn doctor(cfg: &Config, lang: Lang, ping: bool) -> anyhow::Result<i32> {
    let mut problems = 0;
    let ok = |s: &str| println!("{} {s}", ui::green("✓"));
    let bad = |s: &str| println!("{} {s}", ui::red("✗"));
    println!(
        "{} v{} — {} ({})",
        ui::bold("AstroPilot"),
        update::CURRENT,
        lang.t("made in Rust", "hecho en Rust"),
        Platform::current().name()
    );
    println!("{} {}", lang.t("config:", "configuración:"), config::config_path().display());

    // Model and key.
    let creds = Credentials::from_env();
    match ProviderSpec::parse(&cfg.provider) {
        Ok(spec) => {
            let v = spec.vendor();
            if v.local || creds.key(v.id).is_some() {
                ok(&format!("{} {}", lang.t("model:", "modelo:"), spec.to_string_spec()));
            } else {
                problems += 1;
                bad(&format!(
                    "{} {} — {} {}",
                    lang.t("model:", "modelo:"),
                    spec.to_string_spec(),
                    lang.t("set", "define"),
                    v.key_env.unwrap_or("its key")
                ));
            }
            if ping {
                match providers::build(&spec, &creds) {
                    Ok(p) => {
                        let t = std::time::Instant::now();
                        let req = providers::PlanRequest {
                            system: "Reply with the word ok.".into(),
                            user: "ping".into(),
                            image_b64: None,
                            max_tokens: 2048,
                        };
                        match p.stream(req).await {
                            Ok(mut s) => {
                                use futures::StreamExt;
                                let first = s.next().await;
                                match first {
                                    Some(Ok(_)) => ok(&format!(
                                        "{} {} ms",
                                        lang.t("model answers in", "el modelo responde en"),
                                        t.elapsed().as_millis()
                                    )),
                                    other => {
                                        problems += 1;
                                        bad(&format!(
                                            "{} {:?}",
                                            lang.t("model gave no text:", "el modelo no devolvió texto:"),
                                            other.map(|r| r.err().map(|e| e.to_string()))
                                        ));
                                    }
                                }
                            }
                            Err(e) => {
                                problems += 1;
                                bad(&e.to_string());
                            }
                        }
                    }
                    Err(e) => {
                        problems += 1;
                        bad(&e.to_string());
                    }
                }
            }
        }
        Err(e) => {
            problems += 1;
            bad(&e.to_string());
        }
    }
    let keys: Vec<&str> = VENDORS.iter().filter(|v| creds.key(v.id).is_some()).map(|v| v.key_env.unwrap_or(v.id)).collect();
    println!(
        "  {} {}",
        lang.t("keys found (names only):", "claves encontradas (solo nombres):"),
        if keys.is_empty() { "—".to_string() } else { keys.join(", ") }
    );

    // Screen.
    match astropilot_os::displays() {
        Ok(d) if !d.is_empty() => {
            for x in &d {
                ok(&format!(
                    "{} {}: {}x{} @{}x{}",
                    lang.t("display", "pantalla"),
                    x.index,
                    x.width,
                    x.height,
                    x.scale,
                    if x.primary { lang.t(" (primary)", " (principal)") } else { "" }
                ));
            }
            let screen = DesktopScreen::new(cfg.display, cfg.frame_width);
            match astropilot_core::Screen::capture(&screen).await {
                Ok(f) => ok(&format!(
                    "{} {}x{}, {} KB",
                    lang.t("screen capture works:", "la captura funciona:"),
                    f.width,
                    f.height,
                    f.jpeg.len() / 1024
                )),
                Err(e) => {
                    problems += 1;
                    bad(&format!("{} {e}", lang.t("screen capture:", "captura de pantalla:")));
                }
            }
        }
        Ok(_) | Err(_) => {
            problems += 1;
            bad(lang.t("no display found (headless session?)", "no hay pantalla (¿sesión sin escritorio?)"));
        }
    }
    match DesktopExecutor::new() {
        Ok(_) => ok(lang.t("input can be posted", "se puede enviar entrada")),
        Err(e) => {
            problems += 1;
            bad(&e.to_string());
        }
    }
    let exec_ok = Watchdog::start(Default::default(), Default::default(), |_| {}).is_some();
    if exec_ok {
        ok(lang.t("Esc twice can stop AstroPilot", "Esc dos veces puede detener AstroPilot"));
    } else {
        problems += 1;
        bad(lang.t(
            "cannot read the keyboard: Esc twice would not work, so acting is disabled",
            "no se puede leer el teclado: Esc dos veces no funcionaría, así que actuar está desactivado",
        ));
    }
    println!("{} {}", lang.t("mode:", "modo:"), cfg.mode);
    println!(
        "{} {}",
        lang.t("confirmations:", "confirmaciones:"),
        if cfg.confirmations {
            lang.t("on", "activadas")
        } else {
            lang.t("off (quit/close still ask)", "desactivadas (salir/cerrar siguen preguntando)")
        }
    );

    notice::maybe_print(cfg, lang).await;
    if problems == 0 {
        println!("\n{}", ui::green(lang.t("Ready.", "Listo.")));
        Ok(0)
    } else {
        println!("\n{} {problems}", ui::amber(lang.t("Things to fix:", "Cosas por arreglar:")));
        Ok(1)
    }
}
