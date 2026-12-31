//! Model providers. One `vendor:model` string picks the planner. Every adapter
//! is a thin streaming HTTP client: no vendor SDKs.
//!
//! | Provider string               | Uses                                         |
//! |-------------------------------|----------------------------------------------|
//! | `openai:<model>`              | OpenAI Chat Completions, streamed            |
//! | `anthropic:<model>`           | Anthropic Messages API, streamed             |
//! | `gemini:<model>`              | Google Gemini, streamed                      |
//! | `openrouter:<vendor/model>`   | any model on OpenRouter                      |
//! | `groq:` `deepseek:` `mistral:` `xai:` `together:` | their OpenAI-compatible APIs |
//! | `ollama:` `lmstudio:` `llamacpp:` `vllm:` | local servers, no key           |
//! | `openai-compatible:<model>`   | any server at `ASTROPILOT_OPENAI_COMPATIBLE_BASE_URL` |
//! | `demo`                        | scripted, offline, no key                    |

mod anthropic;
mod demo;
mod gemini;
mod openai;
pub mod sse;

pub use demo::DemoPlanner;

use crate::redact::redact;
use async_trait::async_trait;
use futures::stream::BoxStream;
use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

/// One planning request: a system prompt, a user message and maybe a frame.
#[derive(Debug, Clone)]
pub struct PlanRequest {
    pub system: String,
    pub user: String,
    /// JPEG frame, base64.
    pub image_b64: Option<String>,
    pub max_tokens: u32,
}

pub type TextStream = BoxStream<'static, anyhow::Result<String>>;

#[async_trait]
pub trait Planner: Send + Sync {
    /// `vendor:model`, for logs and the UI.
    fn name(&self) -> String;
    /// Where the data goes, for the privacy notice ("OpenAI", "this computer").
    fn destination(&self) -> String;
    /// Start streaming the reply. Errors before the first token are returned
    /// here, so a fallback can take over.
    async fn stream(&self, req: PlanRequest) -> anyhow::Result<TextStream>;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Wire {
    OpenAi,
    Anthropic,
    Gemini,
    Demo,
}

/// Static facts about a vendor.
#[derive(Debug, Clone)]
pub struct Vendor {
    pub id: &'static str,
    pub label: &'static str,
    pub wire: Wire,
    pub base_url: &'static str,
    pub key_env: Option<&'static str>,
    pub default_model: &'static str,
    pub local: bool,
}

pub const VENDORS: &[Vendor] = &[
    Vendor {
        id: "openai",
        label: "OpenAI",
        wire: Wire::OpenAi,
        base_url: "https://api.openai.com/v1",
        key_env: Some("OPENAI_API_KEY"),
        default_model: "gpt-5-mini",
        local: false,
    },
    Vendor {
        id: "anthropic",
        label: "Anthropic",
        wire: Wire::Anthropic,
        base_url: "https://api.anthropic.com/v1",
        key_env: Some("ANTHROPIC_API_KEY"),
        default_model: "claude-haiku-5-5",
        local: false,
    },
    Vendor {
        id: "gemini",
        label: "Google Gemini",
        wire: Wire::Gemini,
        base_url: "https://generativelanguage.googleapis.com/v1beta",
        key_env: Some("GEMINI_API_KEY"),
        default_model: "gemini-3.1-flash-lite",
        local: false,
    },
    Vendor {
        id: "openrouter",
        label: "OpenRouter",
        wire: Wire::OpenAi,
        base_url: "https://openrouter.ai/api/v1",
        key_env: Some("OPENROUTER_API_KEY"),
        default_model: "google/gemini-3.1-flash-lite",
        local: false,
    },
    Vendor {
        id: "groq",
        label: "Groq",
        wire: Wire::OpenAi,
        base_url: "https://api.groq.com/openai/v1",
        key_env: Some("GROQ_API_KEY"),
        default_model: "meta-llama/llama-4-scout-17b-16e-instruct",
        local: false,
    },
    Vendor {
        id: "deepseek",
        label: "DeepSeek",
        wire: Wire::OpenAi,
        base_url: "https://api.deepseek.com/v1",
        key_env: Some("DEEPSEEK_API_KEY"),
        default_model: "deepseek-chat",
        local: false,
    },
    Vendor {
        id: "mistral",
        label: "Mistral",
        wire: Wire::OpenAi,
        base_url: "https://api.mistral.ai/v1",
        key_env: Some("MISTRAL_API_KEY"),
        default_model: "mistral-medium-latest",
        local: false,
    },
    Vendor {
        id: "xai",
        label: "xAI",
        wire: Wire::OpenAi,
        base_url: "https://api.x.ai/v1",
        key_env: Some("XAI_API_KEY"),
        default_model: "grok-4-fast",
        local: false,
    },
    Vendor {
        id: "together",
        label: "Together AI",
        wire: Wire::OpenAi,
        base_url: "https://api.together.xyz/v1",
        key_env: Some("TOGETHER_API_KEY"),
        default_model: "Qwen/Qwen2.5-VL-72B-Instruct",
        local: false,
    },
    Vendor {
        id: "ollama",
        label: "Ollama (this computer)",
        wire: Wire::OpenAi,
        base_url: "http://127.0.0.1:11434/v1",
        key_env: Some("OLLAMA_API_KEY"),
        default_model: "qwen2.5vl:7b",
        local: true,
    },
    Vendor {
        id: "lmstudio",
        label: "LM Studio (this computer)",
        wire: Wire::OpenAi,
        base_url: "http://127.0.0.1:1234/v1",
        key_env: None,
        default_model: "qwen2.5-vl-7b-instruct",
        local: true,
    },
    Vendor {
        id: "llamacpp",
        label: "llama.cpp (this computer)",
        wire: Wire::OpenAi,
        base_url: "http://127.0.0.1:8080/v1",
        key_env: None,
        default_model: "default",
        local: true,
    },
    Vendor {
        id: "vllm",
        label: "vLLM",
        wire: Wire::OpenAi,
        base_url: "http://127.0.0.1:8000/v1",
        key_env: Some("VLLM_API_KEY"),
        default_model: "Qwen/Qwen2.5-VL-7B-Instruct",
        local: true,
    },
    Vendor {
        id: "openai-compatible",
        label: "OpenAI-compatible server",
        wire: Wire::OpenAi,
        base_url: "http://127.0.0.1:8000/v1",
        key_env: Some("OPENAI_COMPATIBLE_API_KEY"),
        default_model: "default",
        local: true,
    },
    Vendor { id: "demo", label: "Demo (offline)", wire: Wire::Demo, base_url: "", key_env: None, default_model: "demo", local: true },
];

pub fn vendor(id: &str) -> Option<&'static Vendor> {
    let id = match id {
        "claude" => "anthropic",
        "google" => "gemini",
        "lm-studio" => "lmstudio",
        "llama.cpp" | "llama-cpp" => "llamacpp",
        "fake" => "demo",
        o => o,
    };
    VENDORS.iter().find(|v| v.id == id)
}

/// A parsed `vendor:model` string.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProviderSpec {
    pub vendor: String,
    pub model: String,
}

impl ProviderSpec {
    pub fn parse(s: &str) -> anyhow::Result<Self> {
        let s = s.trim();
        let (v, m) = match s.split_once(':') {
            Some((v, m)) => (v.trim().to_lowercase(), m.trim().to_string()),
            None => (s.to_lowercase(), String::new()),
        };
        let vend = vendor(&v).ok_or_else(|| {
            anyhow::anyhow!("unknown provider `{v}`; try one of: {}", VENDORS.iter().map(|v| v.id).collect::<Vec<_>>().join(", "))
        })?;
        let model = if m.is_empty() { vend.default_model.to_string() } else { m };
        Ok(Self { vendor: vend.id.to_string(), model })
    }

    pub fn vendor(&self) -> &'static Vendor {
        vendor(&self.vendor).expect("checked in parse")
    }

    pub fn to_string_spec(&self) -> String {
        format!("{}:{}", self.vendor, self.model)
    }
}

/// Where keys and base URLs come from. The desktop app fills `keys` from the
/// OS keychain; the CLI reads the environment.
#[derive(Debug, Clone, Default)]
pub struct Credentials {
    pub keys: HashMap<String, String>,
    pub base_urls: HashMap<String, String>,
}

impl Credentials {
    pub fn from_env() -> Self {
        let mut c = Self::default();
        for v in VENDORS {
            if let Some(env) = v.key_env {
                if let Ok(k) = std::env::var(env) {
                    if !k.trim().is_empty() {
                        c.keys.insert(v.id.to_string(), k.trim().to_string());
                    }
                }
            }
            let url_env = format!("ASTROPILOT_{}_BASE_URL", v.id.to_uppercase().replace('-', "_"));
            if let Ok(u) = std::env::var(url_env) {
                c.base_urls.insert(v.id.to_string(), u);
            }
        }
        c
    }

    pub fn key(&self, vendor: &str) -> Option<&str> {
        self.keys.get(vendor).map(String::as_str)
    }

    pub fn base_url(&self, v: &Vendor) -> String {
        self.base_urls.get(v.id).cloned().unwrap_or_else(|| v.base_url.to_string())
    }

    pub fn secret_values(&self) -> Vec<&str> {
        self.keys.values().map(String::as_str).collect()
    }
}

pub fn http_client() -> reqwest::Client {
    reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(10))
        .read_timeout(Duration::from_secs(90))
        .user_agent(concat!("AstroPilot/", env!("CARGO_PKG_VERSION")))
        .build()
        .expect("http client")
}

fn is_loopback(url: &str) -> bool {
    let host = url.split("://").nth(1).unwrap_or(url).split('/').next().unwrap_or_default();
    ["127.0.0.1", "localhost", "[::1]"].iter().any(|h| host == *h || host.starts_with(&format!("{h}:")))
}

/// Everyone outside this computer who can receive the screen during a task:
/// the planner and its fallbacks. Empty when all of them run here.
pub fn recipients(main: &str, fallbacks: &[String], creds: &Credentials) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for s in std::iter::once(main).chain(fallbacks.iter().map(String::as_str)) {
        let Ok(spec) = ProviderSpec::parse(s) else { continue };
        let v = spec.vendor();
        let base = creds.base_url(v);
        if v.wire == Wire::Demo || is_loopback(&base) {
            continue;
        }
        let who = if base == v.base_url { v.label.to_string() } else { format!("{} ({base})", v.label) };
        if !out.contains(&who) {
            out.push(who);
        }
    }
    out
}

/// Build a planner for a spec.
pub fn build(spec: &ProviderSpec, creds: &Credentials) -> anyhow::Result<Arc<dyn Planner>> {
    let v = spec.vendor();
    let key = creds.key(v.id).map(str::to_string);
    if !v.local && key.is_none() {
        anyhow::bail!(
            "no key for {} — set {} or save it in the app / falta la clave de {}",
            v.label,
            v.key_env.unwrap_or("its key"),
            v.label
        );
    }
    let base = creds.base_url(v);
    let client = http_client();
    Ok(match v.wire {
        Wire::OpenAi => Arc::new(openai::OpenAiCompat::new(client, v, base, spec.model.clone(), key)),
        Wire::Anthropic => Arc::new(anthropic::Anthropic::new(client, base, spec.model.clone(), key.unwrap_or_default())),
        Wire::Gemini => Arc::new(gemini::Gemini::new(client, base, spec.model.clone(), key.unwrap_or_default())),
        Wire::Demo => Arc::new(DemoPlanner::default()),
    })
}

/// Tries each planner in turn until one starts streaming.
pub struct Fallback {
    pub planners: Vec<Arc<dyn Planner>>,
    pub secrets: Vec<String>,
}

#[async_trait]
impl Planner for Fallback {
    fn name(&self) -> String {
        self.planners.iter().map(|p| p.name()).collect::<Vec<_>>().join(" → ")
    }
    fn destination(&self) -> String {
        let mut all: Vec<String> = self.planners.iter().map(|p| p.destination()).collect();
        all.dedup();
        all.join(" + ")
    }
    async fn stream(&self, req: PlanRequest) -> anyhow::Result<TextStream> {
        let mut errors = Vec::new();
        for p in &self.planners {
            match p.stream(req.clone()).await {
                Ok(s) => return Ok(s),
                Err(e) => {
                    let secrets: Vec<&str> = self.secrets.iter().map(String::as_str).collect();
                    tracing::warn!("{} failed, trying the next model: {}", p.name(), redact(&e.to_string(), &secrets));
                    errors.push(format!("{}: {}", p.name(), redact(&e.to_string(), &secrets)));
                }
            }
        }
        anyhow::bail!("every model failed / todos los modelos fallaron:\n{}", errors.join("\n"))
    }
}

/// Build the main planner plus its fallbacks.
pub fn build_chain(main: &str, fallbacks: &[String], creds: &Credentials) -> anyhow::Result<Arc<dyn Planner>> {
    let mut planners = vec![build(&ProviderSpec::parse(main)?, creds)?];
    for f in fallbacks {
        match ProviderSpec::parse(f).and_then(|s| build(&s, creds)) {
            Ok(p) => planners.push(p),
            Err(e) => tracing::warn!("fallback {f} skipped: {e}"),
        }
    }
    if planners.len() == 1 {
        return Ok(planners.pop().unwrap());
    }
    Ok(Arc::new(Fallback { planners, secrets: creds.keys.values().cloned().collect() }))
}

/// Turn an HTTP error response into a short message with secrets scrubbed.
pub(crate) async fn http_error(resp: reqwest::Response, who: &str, secrets: &[&str]) -> anyhow::Error {
    let status = resp.status();
    let body = resp.text().await.unwrap_or_default();
    let msg = serde_json::from_str::<serde_json::Value>(&body)
        .ok()
        .and_then(|v| {
            v.pointer("/error/message")
                .or_else(|| v.pointer("/error"))
                .or_else(|| v.pointer("/message"))
                .and_then(|m| m.as_str().map(str::to_string))
        })
        .unwrap_or_else(|| body.chars().take(300).collect());
    anyhow::anyhow!("{who} answered {status}: {}", redact(&msg, secrets))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spec_parsing() {
        let s = ProviderSpec::parse("openrouter:anthropic/claude-haiku-5.5").unwrap();
        assert_eq!(s.vendor, "openrouter");
        assert_eq!(s.model, "anthropic/claude-haiku-5.5");
        assert_eq!(ProviderSpec::parse("ollama").unwrap().model, "qwen2.5vl:7b");
        assert_eq!(ProviderSpec::parse("claude:claude-opus-5-5").unwrap().vendor, "anthropic");
        assert!(ProviderSpec::parse("nope:x").is_err());
    }

    #[test]
    fn who_gets_the_screen() {
        let mut c = Credentials::default();
        assert!(recipients("ollama", &["demo".into()], &c).is_empty());
        assert_eq!(recipients("ollama", &["openai:x".into(), "openai:y".into(), "gemini".into()], &c), vec!["OpenAI", "Google Gemini"]);
        // A "local" vendor pointed at another machine is not local.
        c.base_urls.insert("ollama".into(), "https://gpu.example.com/v1".into());
        assert_eq!(recipients("ollama", &[], &c).len(), 1);
        assert!(!is_loopback("http://127.0.0.1.example.com/v1"));
    }

    #[test]
    fn missing_key_is_reported() {
        let e = build(&ProviderSpec::parse("openai:gpt-5").unwrap(), &Credentials::default()).err().unwrap();
        assert!(e.to_string().contains("OPENAI_API_KEY"));
        assert!(build(&ProviderSpec::parse("ollama").unwrap(), &Credentials::default()).is_ok());
    }
}
