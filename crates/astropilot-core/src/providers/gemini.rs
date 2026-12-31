//! Google Gemini `streamGenerateContent`, as SSE.

use super::sse::{self, Piece};
use super::{http_error, PlanRequest, Planner, TextStream};
use async_trait::async_trait;
use serde_json::{json, Value};

pub struct Gemini {
    client: reqwest::Client,
    base: String,
    model: String,
    key: String,
}

impl Gemini {
    pub fn new(client: reqwest::Client, base: String, model: String, key: String) -> Self {
        Self { client, base: base.trim_end_matches('/').to_string(), model, key }
    }
}

#[async_trait]
impl Planner for Gemini {
    fn name(&self) -> String {
        format!("gemini:{}", self.model)
    }
    fn destination(&self) -> String {
        "Google".into()
    }

    async fn stream(&self, req: PlanRequest) -> anyhow::Result<TextStream> {
        let mut parts = vec![json!({"text": req.user})];
        if let Some(img) = &req.image_b64 {
            parts.push(json!({"inline_data": {"mime_type": "image/jpeg", "data": img}}));
        }
        let body = json!({
            "system_instruction": {"parts": [{"text": req.system}]},
            "contents": [{"role": "user", "parts": parts}],
            "generationConfig": {"maxOutputTokens": req.max_tokens},
        });
        let url = format!("{}/models/{}:streamGenerateContent?alt=sse", self.base, self.model);
        let resp = self
            .client
            .post(url)
            .header("x-goog-api-key", &self.key)
            .json(&body)
            .send()
            .await
            .map_err(|e| anyhow::anyhow!("Gemini unreachable: {}", e.without_url()))?;
        if !resp.status().is_success() {
            return Err(http_error(resp, "Gemini", &[&self.key]).await);
        }
        Ok(sse::text_stream(resp.bytes_stream(), parse))
    }
}

fn parse(data: &str) -> Piece {
    let Ok(v) = serde_json::from_str::<Value>(data) else { return Piece::Skip };
    if let Some(r) = v.pointer("/promptFeedback/blockReason").and_then(Value::as_str) {
        return Piece::Fail(format!("Gemini declined this request / Gemini rechazó la petición ({r})"));
    }
    // The last event can carry both text and the finish reason.
    let text: String = v
        .pointer("/candidates/0/content/parts")
        .and_then(Value::as_array)
        .map(|ps| {
            ps.iter()
                .filter(|p| p.get("thought") != Some(&Value::Bool(true)))
                .filter_map(|p| p.get("text").and_then(Value::as_str))
                .collect()
        })
        .unwrap_or_default();
    match v.pointer("/candidates/0/finishReason").and_then(Value::as_str) {
        None if text.is_empty() => Piece::Skip,
        None => Piece::Text(text),
        Some("STOP") if text.is_empty() => Piece::End,
        Some("STOP") => Piece::LastText(text),
        Some("MAX_TOKENS") => Piece::CutOff,
        Some(r) => Piece::Fail(format!("Gemini declined this request / Gemini rechazó la petición ({r})")),
    }
}
