//! Anthropic Messages API, streamed.

use super::{http_error, sse, PlanRequest, Planner, TextStream};
use async_trait::async_trait;
use futures::StreamExt;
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
        let body = json!({
            "model": self.model,
            "max_tokens": req.max_tokens,
            "temperature": req.temperature,
            "stream": true,
            "system": req.system,
            "messages": [{"role": "user", "content": content}],
        });
        let resp = self
            .client
            .post(format!("{}/messages", self.base))
            .header("x-api-key", &self.key)
            .header("anthropic-version", "2023-06-01")
            .json(&body)
            .send()
            .await
            .map_err(|e| anyhow::anyhow!("Anthropic unreachable: {e}"))?;
        if !resp.status().is_success() {
            return Err(http_error(resp, "Anthropic", &[&self.key]).await);
        }
        let s = sse::data_lines(resp.bytes_stream()).filter_map(|item| async move {
            match item {
                Err(e) => Some(Err(e)),
                Ok(data) => {
                    let v: Value = serde_json::from_str(&data).ok()?;
                    match v.get("type").and_then(Value::as_str) {
                        Some("content_block_delta") => v
                            .pointer("/delta/text")
                            .and_then(Value::as_str)
                            .map(|t| Ok(t.to_string())),
                        Some("error") => Some(Err(anyhow::anyhow!(
                            "{}",
                            v.pointer("/error/message").and_then(Value::as_str).unwrap_or("Anthropic error")
                        ))),
                        _ => None,
                    }
                }
            }
        });
        Ok(s.boxed())
    }
}
