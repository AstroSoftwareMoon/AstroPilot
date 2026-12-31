//! Anthropic Messages API, streamed.

use super::sse::{self, Piece};
use super::{http_error, PlanRequest, Planner, TextStream};
use async_trait::async_trait;
use serde_json::{json, Value};

pub struct Anthropic {
    client: reqwest::Client,
    base: String,
    model: String,
    key: String,
}

impl Anthropic {
    pub fn new(client: reqwest::Client, base: String, model: String, key: String) -> Self {
        Self { client, base: base.trim_end_matches('/').to_string(), model, key }
    }
}

impl Anthropic {
    async fn send(&self, body: &Value) -> anyhow::Result<reqwest::Response> {
        self.client
            .post(format!("{}/messages", self.base))
            .header("x-api-key", &self.key)
            .header("anthropic-version", "2023-06-01")
            .json(body)
            .send()
            .await
            .map_err(|e| anyhow::anyhow!("Anthropic unreachable: {}", e.without_url()))
    }
}

#[async_trait]
impl Planner for Anthropic {
    fn name(&self) -> String {
        format!("anthropic:{}", self.model)
    }
    fn destination(&self) -> String {
        "Anthropic".into()
    }

    async fn stream(&self, req: PlanRequest) -> anyhow::Result<TextStream> {
        let mut content = Vec::new();
        if let Some(img) = &req.image_b64 {
            content.push(json!({"type": "image", "source": {"type": "base64", "media_type": "image/jpeg", "data": img}}));
        }
        content.push(json!({"type": "text", "text": req.user}));
        // No temperature: current Claude models reject it. Thinking is on by
        // default there; low effort keeps the first click fast.
        let mut body = json!({
            "model": self.model,
            "max_tokens": req.max_tokens,
            "stream": true,
            // The instructions repeat on every step: cache them.
            "system": [{"type": "text", "text": req.system, "cache_control": {"type": "ephemeral"}}],
            "messages": [{"role": "user", "content": content}],
            "output_config": {"effort": "low"},
        });
        let mut resp = self.send(&body).await?;
        // Older models do not know `effort`.
        if resp.status() == reqwest::StatusCode::BAD_REQUEST {
            body.as_object_mut().expect("object").remove("output_config");
            resp = self.send(&body).await?;
        }
        if !resp.status().is_success() {
            return Err(http_error(resp, "Anthropic", &[&self.key]).await);
        }
        Ok(sse::text_stream(resp.bytes_stream(), parse))
    }
}

fn parse(data: &str) -> Piece {
    let Ok(v) = serde_json::from_str::<Value>(data) else { return Piece::Skip };
    match v.get("type").and_then(Value::as_str) {
        Some("content_block_delta") => match v.pointer("/delta/text").and_then(Value::as_str) {
            Some(t) => Piece::Text(t.to_string()),
            None => Piece::Skip, // thinking
        },
        Some("message_delta") => match v.pointer("/delta/stop_reason").and_then(Value::as_str) {
            Some("max_tokens") => Piece::CutOff,
            Some("refusal") => Piece::Fail("Claude declined this request / Claude rechazó la petición".into()),
            _ => Piece::Skip,
        },
        Some("message_stop") => Piece::End,
        Some("error") => Piece::Fail(v.pointer("/error/message").and_then(Value::as_str).unwrap_or("Anthropic error").to_string()),
        _ => Piece::Skip,
    }
}
