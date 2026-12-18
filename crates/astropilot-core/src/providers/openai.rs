//! OpenAI Chat Completions, streamed. Also OpenRouter, Groq, DeepSeek,
//! Mistral, xAI, Together, Ollama, LM Studio, llama.cpp and vLLM.

use super::{http_error, sse, PlanRequest, Planner, TextStream, Vendor};
use async_trait::async_trait;
use futures::StreamExt;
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

#[async_trait]
impl Planner for OpenAiCompat {
    fn name(&self) -> String {
        format!("{}:{}", self.vendor.id, self.model)
    }

    fn destination(&self) -> String {
        if self.vendor.local && (self.base.contains("127.0.0.1") || self.base.contains("localhost")) {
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
        // OpenAI's newer models take max_completion_tokens; the rest max_tokens.
        if self.vendor.id == "openai" {
            body["max_completion_tokens"] = json!(req.max_tokens);
        } else {
            body["max_tokens"] = json!(req.max_tokens);
            body["temperature"] = json!(req.temperature);
        }
        let mut r = self.client.post(format!("{}/chat/completions", self.base)).json(&body);
        if let Some(k) = &self.key {
            r = r.bearer_auth(k);
        }
        if self.vendor.id == "openrouter" {
            r = r
                .header("HTTP-Referer", "https://github.com/AstroSoftwareMoon/AstroPilot")
                .header("X-Title", "AstroPilot");
        }
        let resp = r.send().await.map_err(|e| anyhow::anyhow!("{} unreachable: {e}", self.vendor.label))?;
        if !resp.status().is_success() {
            let secrets: Vec<&str> = self.key.iter().map(String::as_str).collect();
            return Err(http_error(resp, self.vendor.label, &secrets).await);
        }
        let s = sse::data_lines(resp.bytes_stream()).filter_map(|item| async move {
            match item {
                Err(e) => Some(Err(e)),
                Ok(data) => {
                    let v: Value = serde_json::from_str(&data).ok()?;
                    if let Some(err) = v.pointer("/error/message").and_then(Value::as_str) {
                        return Some(Err(anyhow::anyhow!("{err}")));
                    }
                    v.pointer("/choices/0/delta/content")
                        .and_then(Value::as_str)
                        .filter(|t| !t.is_empty())
                        .map(|t| Ok(t.to_string()))
                }
            }
        });
        Ok(s.boxed())
    }
}
