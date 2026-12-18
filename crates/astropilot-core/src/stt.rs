//! Speech to text over the OpenAI-compatible `/audio/transcriptions` API:
//! OpenAI, Groq, or a whisper.cpp server on this computer (`local:`), so your
//! voice can stay on your machine.

use crate::providers::{http_client, http_error, Credentials};
use std::time::Duration;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SttSpec {
    pub vendor: String,
    pub model: String,
    pub base_url: String,
    pub key_vendor: Option<String>,
}

impl SttSpec {
    pub fn parse(s: &str, creds: &Credentials) -> anyhow::Result<Self> {
        let (v, m) = s.split_once(':').unwrap_or((s, ""));
        let v = v.trim().to_lowercase();
        let (base, model, key) = match v.as_str() {
            "openai" => ("https://api.openai.com/v1".to_string(), if m.is_empty() { "gpt-4o-mini-transcribe" } else { m }, Some("openai")),
            "groq" => ("https://api.groq.com/openai/v1".to_string(), if m.is_empty() { "whisper-large-v3-turbo" } else { m }, Some("groq")),
            "local" | "whisper-local" | "whisper.cpp" => (
                std::env::var("ASTROPILOT_WHISPER_BASE_URL").unwrap_or_else(|_| "http://127.0.0.1:8178/v1".into()),
                if m.is_empty() { "whisper-1" } else { m },
                None,
            ),
            o => anyhow::bail!("unknown speech-to-text `{o}` (openai, groq, local)"),
        };
        let base = creds.base_urls.get(&format!("stt-{v}")).cloned().unwrap_or(base);
        Ok(Self { vendor: v, model: model.to_string(), base_url: base, key_vendor: key.map(str::to_string) })
    }

    pub fn is_local(&self) -> bool {
        self.key_vendor.is_none()
    }
}

/// Transcribe one clip. `mime` like `audio/webm`, `audio/wav`.
pub async fn transcribe(spec: &SttSpec, creds: &Credentials, audio: Vec<u8>, mime: &str, language: Option<&str>) -> anyhow::Result<String> {
    if spec.is_local() {
        // Voice stays here: only a loopback address is accepted.
        let host_ok = spec.base_url.starts_with("http://127.0.0.1")
            || spec.base_url.starts_with("http://[::1]")
            || spec.base_url.starts_with("http://localhost");
        anyhow::ensure!(host_ok, "local speech-to-text must be on 127.0.0.1 / el reconocimiento local debe estar en 127.0.0.1");
    }
    let ext = match mime {
        m if m.contains("wav") => "wav",
        m if m.contains("ogg") => "ogg",
        m if m.contains("mp4") || m.contains("m4a") => "m4a",
        m if m.contains("mpeg") || m.contains("mp3") => "mp3",
        _ => "webm",
    };
    let part = reqwest::multipart::Part::bytes(audio).file_name(format!("speech.{ext}")).mime_str(mime)?;
    let mut form = reqwest::multipart::Form::new().part("file", part).text("model", spec.model.clone());
    if let Some(l) = language.filter(|l| !l.is_empty()) {
        form = form.text("language", l.to_string());
    }
    let client = if spec.is_local() {
        reqwest::Client::builder().no_proxy().redirect(reqwest::redirect::Policy::none()).timeout(Duration::from_secs(120)).build()?
    } else {
        http_client()
    };
    let mut req = client.post(format!("{}/audio/transcriptions", spec.base_url.trim_end_matches('/'))).multipart(form);
    let mut secrets = Vec::new();
    if let Some(kv) = &spec.key_vendor {
        let key = creds.key(kv).ok_or_else(|| anyhow::anyhow!("no {kv} key for speech-to-text / falta la clave de {kv}"))?;
        secrets.push(key.to_string());
        req = req.bearer_auth(key);
    }
    let resp = req.send().await?;
    if !resp.status().is_success() {
        let s: Vec<&str> = secrets.iter().map(String::as_str).collect();
        return Err(http_error(resp, "speech-to-text", &s).await);
    }
    let v: serde_json::Value = resp.json().await?;
    Ok(v.get("text").and_then(|t| t.as_str()).unwrap_or_default().trim().to_string())
}
