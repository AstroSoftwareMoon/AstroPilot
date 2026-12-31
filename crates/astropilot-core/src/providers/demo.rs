//! The Demo model: scripted, offline, no key. It "searches" on the demo
//! desktop so the whole pipeline — streaming, parsing, the gate, the
//! executor and the overlay — can be tried without any account.

use super::{PlanRequest, Planner, TextStream};
use crate::frame::demo_targets;
use crate::grammar::quote;
use async_trait::async_trait;
use futures::StreamExt;
use std::time::Duration;

#[derive(Debug, Default, Clone)]
pub struct DemoPlanner {
    /// Delay between streamed chunks (0 in tests).
    pub chunk_delay_ms: u64,
}

fn field<'a>(user: &'a str, key: &str) -> Option<&'a str> {
    user.lines().find_map(|l| l.strip_prefix(key)).map(str::trim)
}

/// The search term in "search for Jev" / "busca Jev en el directorio".
pub fn search_term(task: &str) -> String {
    let lower = task.to_lowercase();
    for p in ["search for ", "look up ", "find ", "busca a ", "buscar a ", "encuentra a ", "busca ", "buscar ", "encuentra "] {
        if let Some(i) = lower.find(p) {
            let rest = &task[i + p.len()..];
            let end =
                [" in ", " on ", " en ", " del ", " de la "].iter().filter_map(|s| rest.to_lowercase().find(s)).min().unwrap_or(rest.len());
            let t = rest[..end].trim().trim_matches(['"', '\'', '.']);
            if !t.is_empty() {
                return t.to_string();
            }
        }
    }
    task.trim().chars().take(40).collect()
}

impl DemoPlanner {
    pub fn script(user: &str) -> String {
        let task = field(user, "Task:").unwrap_or("hello");
        let step: u32 = field(user, "Step:").and_then(|s| s.split('/').next()?.trim().parse().ok()).unwrap_or(1);
        let (w, h) = field(user, "Frame:")
            .and_then(|s| {
                let (w, h) = s.split_once('x')?;
                Some((w.trim().parse().ok()?, h.split_whitespace().next()?.parse().ok()?))
            })
            .unwrap_or((1280u32, 800u32));
        let guide = field(user, "Mode:").map(|m| m.starts_with("guide")).unwrap_or(false);
        let ((fx, fy), (bx, by)) = demo_targets(w, h);
        let term = search_term(task);
        let es = field(user, "Language:").map(|l| l.starts_with("es")).unwrap_or(false);
        if guide {
            let (say, l1, l2) = if es {
                ("Escribe en el campo de búsqueda y pulsa Buscar.", "1. Escribe aquí", "2. Pulsa Buscar")
            } else {
                ("Type in the search field, then press Search.", "1. Type here", "2. Press Search")
            };
            return format!(
                "say {}\npoint {fx} {fy} {}\narrow {fx} {} {bx} {by}\npoint {bx} {by} {}\ndone {}\n",
                quote(say),
                quote(l1),
                fy + 40,
                quote(l2),
                quote(if es { "Te he mostrado dónde." } else { "Showed you where." })
            );
        }
        if step <= 1 {
            format!(
                "I can see a search field and a Search button.\nclick {fx} {fy} \"Search field\"\npress primary+a\ntype {}\nclick {bx} {by} \"Search\"\nwait 300\n",
                quote(&term)
            )
        } else {
            let summary = if es { format!("Busqué {term}.") } else { format!("Searched for {term}.") };
            format!("The results are showing.\ndone {}\n", quote(&summary))
        }
    }
}

#[async_trait]
impl Planner for DemoPlanner {
    fn name(&self) -> String {
        "demo".into()
    }
    fn destination(&self) -> String {
        "nobody — offline demo / nadie — demo sin conexión".into()
    }
    async fn stream(&self, req: PlanRequest) -> anyhow::Result<TextStream> {
        let script = Self::script(&req.user);
        let delay = self.chunk_delay_ms;
        // Stream in small chunks, cutting lines in the middle on purpose.
        let chars: Vec<char> = script.chars().collect();
        let chunks: Vec<String> = chars.chunks(7).map(|c| c.iter().collect()).collect();
        let s = futures::stream::iter(chunks).then(move |c| async move {
            if delay > 0 {
                tokio::time::sleep(Duration::from_millis(delay)).await;
            }
            Ok(c)
        });
        Ok(s.boxed())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn term() {
        assert_eq!(search_term("search for Jev in the directory"), "Jev");
        assert_eq!(search_term("busca Jev en el directorio"), "Jev");
        assert_eq!(search_term("busca a Ada en el directorio"), "Ada");
    }

    #[test]
    fn script_steps() {
        let s = DemoPlanner::script("Task: search for Jev\nStep: 1/8\nFrame: 1280x800\n");
        assert!(s.contains("type \"Jev\""));
        assert!(s.contains("\"Search\""));
        let s = DemoPlanner::script("Task: search for Jev\nStep: 2/8\nFrame: 1280x800\n");
        assert!(s.contains("done"));
    }
}
