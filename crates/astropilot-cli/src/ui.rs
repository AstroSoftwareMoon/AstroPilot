//! Terminal output, in the AstroPilot palette (indigo, cyan, amber).

use astropilot_core::{Event, Lang, OutcomeKind};
use std::io::IsTerminal;
use std::sync::LazyLock;

static COLOR: LazyLock<bool> = LazyLock::new(|| std::io::stderr().is_terminal() && std::env::var_os("NO_COLOR").is_none());

fn paint(code: &str, s: &str) -> String {
    if *COLOR {
        format!("\x1b[{code}m{s}\x1b[0m")
    } else {
        s.to_string()
    }
}

pub fn bold(s: &str) -> String {
    paint("1", s)
}
pub fn dim(s: &str) -> String {
    paint("2", s)
}
pub fn red(s: &str) -> String {
    paint("38;2;255;84;98", s)
}
pub fn green(s: &str) -> String {
    paint("38;2;46;213;115", s)
}
pub fn amber(s: &str) -> String {
    paint("38;2;255;176;32", s)
}
pub fn indigo(s: &str) -> String {
    paint("38;2;124;116;255", s)
}
pub fn cyan(s: &str) -> String {
    paint("38;2;0;209;255", s)
}

/// Core messages come as "English / Español": keep the user's language.
pub fn loc(s: &str, l: Lang) -> String {
    match s.split_once(" / ") {
        Some((en, es)) => match l {
            Lang::En => en.to_string(),
            Lang::Es => es.to_string(),
        },
        None => s.to_string(),
    }
}

pub fn print_event(ev: &Event, l: Lang) {
    match ev {
        Event::Started { text, mode, model, destination, .. } => {
            eprintln!("{} {}  {}", indigo("◆"), bold(text), dim(&format!("[{mode} · {model} → {}]", loc(destination, l))));
        }
        Event::Instant { kind } => eprintln!(
            "  {} {}",
            cyan("⚡"),
            dim(&format!("{} ({kind})", l.t("instant command, no model", "comando instantáneo, sin modelo")))
        ),
        Event::Thinking { step } => eprintln!("  {} {}", dim("…"), dim(&format!("{} {step}", l.t("thinking, step", "pensando, paso")))),
        Event::Line { .. } => {}
        Event::Executed { raw, ms } => eprintln!("  {} {raw} {}", green("✓"), dim(&format!("{ms} ms"))),
        Event::Shown { raw } => eprintln!("  {} {raw} {}", cyan("○"), dim(l.t("(dry-run, not posted)", "(simulación, no se envía)"))),
        Event::Refused { raw, reason } => eprintln!("  {} {raw} — {}", red("✗"), loc(reason, l)),
        Event::AskConfirm { request } => eprintln!("  {} {} — {}", amber("?"), bold(&request.line), loc(&request.reason, l)),
        Event::Confirmed { yes, .. } => {
            eprintln!("  {}", if *yes { green(l.t("allowed", "permitido")) } else { amber(l.t("not allowed", "no permitido")) })
        }
        Event::Invalid { raw, error } => eprintln!("  {} {raw} — {error}", amber("?")),
        Event::Say { text } => eprintln!("  {} {text}", indigo("“")),
        Event::Note { text } => eprintln!("  {} {}", dim("•"), dim(&loc(text, l))),
        Event::Ink { raw, .. } => eprintln!("  {} {raw}", cyan("✎")),
        Event::Error { message } => eprintln!("  {} {}", red("!"), loc(message, l)),
        Event::Finished { outcome, summary, steps, actions, ms, .. } => {
            let (mark, word) = match outcome {
                OutcomeKind::Done => (green("●"), l.t("done", "hecho")),
                OutcomeKind::Planned => (cyan("●"), l.t("planned (nothing was posted)", "planificado (no se envió nada)")),
                OutcomeKind::Stopped => (amber("●"), l.t("stopped", "detenido")),
                OutcomeKind::Declined => (amber("●"), l.t("you said no", "dijiste que no")),
                OutcomeKind::Refused => (red("●"), l.t("refused by the safety gate", "rechazado por la puerta de seguridad")),
                OutcomeKind::StepLimit => (amber("●"), l.t("step limit reached", "límite de pasos alcanzado")),
                OutcomeKind::Failed => (red("●"), l.t("failed", "falló")),
            };
            let extra = if summary.is_empty() { String::new() } else { format!(" — {summary}") };
            eprintln!(
                "{mark} {word}{extra} {}",
                dim(&format!(
                    "({steps} {}, {actions} {}, {:.1} s)",
                    l.t("steps", "pasos"),
                    l.t("actions", "acciones"),
                    *ms as f64 / 1000.0
                ))
            );
        }
    }
}
