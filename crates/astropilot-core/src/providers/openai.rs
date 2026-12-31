//! OpenAI Chat Completions, streamed. Also OpenRouter, Groq, DeepSeek,
//! Mistral, xAI, Together, Ollama, LM Studio, llama.cpp and vLLM.

use super::sse::{self, Piece};
use super::{http_error, PlanRequest, Planner, TextStream, Vendor};
use async_trait::async_trait;
use serde_json::{json, Value};

pub struct OpenAiCompat {
    client: reqwest::Client,
    vendor: &'static Vendor,
    base: String,
    model: String,
    key: Option<String>,
}

impl OpenAiCompat {
    pub fn new(client: reqwest::Client, vendor: &'static Vendor, base: String, model: String, key: Option<String>) -> Self {
        Self { client, vendor, base: base.trim_end_matches('/').to_string(), model, key }
    }
}

impl OpenAiCompat {
    async fn send(&self, body: &Value) -> anyhow::Result<reqwest::Response> {
        let mut r = self.client.post(format!("{}/chat/completions", self.base)).json(body);
        if let Some(k) = &self.key {
            r = r.bearer_auth(k);
        }
        if self.vendor.id == "openrouter" {
            r = r.header("HTTP-Referer", "https://github.com/AstroSoftwareMoon/AstroPilot").header("X-Title", "AstroPilot");
        }
        r.send().await.map_err(|e| anyhow::anyhow!("{} unreachable: {}", self.vendor.label, e.without_url()))
    }
}

#[async_trait]
impl Planner for OpenAiCompat {
    fn name(&self) -> String {
        format!("{}:{}", self.vendor.id, self.model)
    }

    fn destination(&self) -> String {
        if super::is_loopback(&self.base) {
            "this computer / este equipo".into()
        } else {
            self.vendor.label.to_string()
        }
    }

    async fn stream(&self, req: PlanRequest) -> anyhow::Result<TextStream> {
        let mut content = vec![json!({"type": "text", "text": req.user})];
        if let Some(img) = &req.image_b64 {
            content.push(json!({"type": "image_url", "image_url": {"url": format!("data:image/jpeg;base64,{img}"), "detail": "high"}}));
        }
        let mut body = json!({
            "model": self.model,
            "stream": true,
            "messages": [
                {"role": "system", "content": req.system},
                {"role": "user", "content": content},
            ],
        });
        // Newer OpenAI models take max_completion_tokens (which includes the
        // hidden reasoning) and reject a temperature; the rest take max_tokens.
        if self.vendor.id == "openai" {
            body["max_completion_tokens"] = json!(req.max_tokens);
            if reasons(&self.model) {
                body["reasoning_effort"] = json!("low");
            }
        } else {
            body["max_tokens"] = json!(req.max_tokens);
        }
        let mut resp = self.send(&body).await?;
        // A model that does not know the optional setting gets the plain request.
        if resp.status() == reqwest::StatusCode::BAD_REQUEST && body.get("reasoning_effort").is_some() {
            body.as_object_mut().expect("object").remove("reasoning_effort");
            resp = self.send(&body).await?;
        }
        if !resp.status().is_success() {
            let secrets: Vec<&str> = self.key.iter().map(String::as_str).collect();
            return Err(http_error(resp, self.vendor.label, &secrets).await);
        }
        Ok(sse::text_stream(resp.bytes_stream(), parse))
    }
}

/// OpenAI models that think before they answer.
fn reasons(model: &str) -> bool {
    let m = model.to_lowercase();
    ["gpt-5", "gpt-6", "gpt-7", "o1", "o3", "o4"].iter().any(|p| m.starts_with(p)) && !m.contains("chat")
}

fn parse(data: &str) -> Piece {
    if data == "[DONE]" {
        return Piece::End;
    }
    let Ok(v) = serde_json::from_str::<Value>(data) else { return Piece::Skip };
    if let Some(err) = v.pointer("/error/message").and_then(Value::as_str) {
        return Piece::Fail(err.to_string());
    }
    let finish = v.pointer("/choices/0/finish_reason").and_then(Value::as_str);
    if let Some(t) = v.pointer("/choices/0/delta/content").and_then(Value::as_str).filter(|t| !t.is_empty()) {
        match finish {
            None => return Piece::Text(t.to_string()),
            Some("length") | Some("content_filter") => {}
            Some(_) => return Piece::LastText(t.to_string()),
        }
    }
    if let Some(t) = v.pointer("/choices/0/delta/refusal").and_then(Value::as_str).filter(|t| !t.is_empty()) {
        return Piece::Fail(format!("the model declined: {t}"));
    }
    match finish {
        Some("length") => Piece::CutOff,
        Some("content_filter") => Piece::Fail("the model declined this request / el modelo rechazó la petición".into()),
        Some(_) => Piece::End,
        None => Piece::Skip,
    }
}
