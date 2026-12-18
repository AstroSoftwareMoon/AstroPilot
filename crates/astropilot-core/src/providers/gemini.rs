//! Google Gemini `streamGenerateContent`, as SSE.

use super::{http_error, sse, PlanRequest, Planner, TextStream};
use async_trait::async_trait;
use futures::StreamExt;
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
            "generationConfig": {"maxOutputTokens": req.max_tokens, "temperature": req.temperature},
        });
        let url = format!("{}/models/{}:streamGenerateContent?alt=sse", self.base, self.model);
        let resp = self
            .client
            .post(url)
            .header("x-goog-api-key", &self.key)
            .json(&body)
            .send()
            .await
            .map_err(|e| anyhow::anyhow!("Gemini unreachable: {e}"))?;
        if !resp.status().is_success() {
            return Err(http_error(resp, "Gemini", &[&self.key]).await);
        }
        let s = sse::data_lines(resp.bytes_stream()).filter_map(|item| async move {
            match item {
                Err(e) => Some(Err(e)),
                Ok(data) => {
                    let v: Value = serde_json::from_str(&data).ok()?;
                    let parts = v.pointer("/candidates/0/content/parts")?.as_array()?;
                    let text: String = parts.iter().filter_map(|p| p.get("text").and_then(Value::as_str)).collect();
                    (!text.is_empty()).then_some(Ok(text))
                }
            }
        });
        Ok(s.boxed())
    }
}
