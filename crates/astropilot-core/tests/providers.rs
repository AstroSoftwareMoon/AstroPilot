//! Each provider adapter against a tiny local SSE server: request shape,
//! streaming parse, and error scrubbing. No network.

use astropilot_core::providers::{build, Credentials, PlanRequest, ProviderSpec};
use futures::StreamExt;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

/// Serve one HTTP response; return the base URL and a handle with the raw request.
async fn serve(status: &'static str, body: String) -> (String, tokio::task::JoinHandle<String>) {
    let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = l.local_addr().unwrap();
    let h = tokio::spawn(async move {
        let (mut s, _) = l.accept().await.unwrap();
        let mut buf = vec![0u8; 65536];
        let mut req = Vec::new();
        loop {
            let n = s.read(&mut buf).await.unwrap();
            req.extend_from_slice(&buf[..n]);
            let text = String::from_utf8_lossy(&req).to_string();
            if let Some(i) = text.find("\r\n\r\n") {
                let len = text
                    .lines()
                    .find_map(|l| l.to_lowercase().strip_prefix("content-length:").map(|v| v.trim().parse::<usize>().unwrap()))
                    .unwrap_or(0);
                if req.len() >= i + 4 + len {
                    break;
                }
            }
            if n == 0 {
                break;
            }
        }
        let resp = format!(
            "HTTP/1.1 {status}\r\ncontent-type: text/event-stream\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
            body.len()
        );
        s.write_all(resp.as_bytes()).await.unwrap();
        String::from_utf8_lossy(&req).to_string()
    });
    (format!("http://{addr}"), h)
}

fn req() -> PlanRequest {
    PlanRequest { system: "sys".into(), user: "Task: x".into(), image_b64: Some("AAAA".into()), max_tokens: 64 }
}

async fn collect(spec: &str, vendor: &str, base: String, key: &str) -> anyhow::Result<String> {
    let mut c = Credentials::default();
    c.keys.insert(vendor.into(), key.into());
    c.base_urls.insert(vendor.into(), base);
    let p = build(&ProviderSpec::parse(spec)?, &c)?;
    let mut s = p.stream(req()).await?;
    let mut out = String::new();
    while let Some(c) = s.next().await {
        out.push_str(&c?);
    }
    Ok(out)
}

#[tokio::test]
async fn openai_compatible_streams() {
    let body = "data: {\"choices\":[{\"delta\":{\"content\":\"click 1 2\\n\"}}]}\n\ndata: {\"choices\":[{\"delta\":{\"content\":\"done\"}}]}\n\ndata: [DONE]\n\n".to_string();
    let (base, h) = serve("200 OK", body).await;
    let out = collect("openrouter:x/y", "openrouter", base, "sk-or-v1-testkeytestkeytestkey").await.unwrap();
    assert_eq!(out, "click 1 2\ndone");
    let raw = h.await.unwrap();
    assert!(raw.starts_with("POST /chat/completions"));
    assert!(raw.contains("Bearer sk-or-v1-testkeytestkeytestkey"));
    assert!(raw.contains("data:image/jpeg;base64,AAAA"));
    assert!(raw.contains("\"stream\":true"));
}

#[tokio::test]
async fn anthropic_streams() {
    let body = "event: message_start\ndata: {\"type\":\"message_start\"}\n\ndata: {\"type\":\"content_block_delta\",\"delta\":{\"type\":\"text_delta\",\"text\":\"press \"}}\n\ndata: {\"type\":\"content_block_delta\",\"delta\":{\"type\":\"text_delta\",\"text\":\"enter\"}}\n\ndata: {\"type\":\"message_stop\"}\n\n".to_string();
    let (base, h) = serve("200 OK", body).await;
    assert_eq!(collect("anthropic:claude-haiku-5-5", "anthropic", base, "sk-ant-key").await.unwrap(), "press enter");
    let raw = h.await.unwrap();
    assert!(raw.starts_with("POST /messages"));
    assert!(raw.contains("x-api-key: sk-ant-key"));
    assert!(raw.contains("\"media_type\":\"image/jpeg\""));
}

#[tokio::test]
async fn gemini_streams() {
    let body =
        "data: {\"candidates\":[{\"content\":{\"parts\":[{\"text\":\"scroll 1 2 0 120\"}]},\"finishReason\":\"STOP\"}]}\n\n".to_string();
    let (base, h) = serve("200 OK", body).await;
    assert_eq!(collect("gemini:gemini-x", "gemini", base, "AIzaKEY").await.unwrap(), "scroll 1 2 0 120");
    let raw = h.await.unwrap();
    assert!(raw.starts_with("POST /models/gemini-x:streamGenerateContent?alt=sse"));
    assert!(raw.contains("x-goog-api-key: AIzaKEY"));
}

#[tokio::test]
async fn errors_are_scrubbed() {
    let body = "{\"error\":{\"message\":\"Incorrect API key provided: sk-proj-abcdefghijklmnopqrstuvwxyz\"}}".to_string();
    let (base, _h) = serve("401 Unauthorized", body).await;
    let e = collect("openai:gpt-x", "openai", base, "sk-proj-abcdefghijklmnopqrstuvwxyz").await.unwrap_err().to_string();
    assert!(e.contains("401"), "{e}");
    assert!(!e.contains("abcdefghijklmnop"), "{e}");
}

#[tokio::test]
async fn cut_off_replies_are_noticed() {
    // Token limit, and a connection that drops before the end marker.
    for body in [
        "data: {\"choices\":[{\"delta\":{\"content\":\"click 51\"}}]}\n\ndata: {\"choices\":[{\"delta\":{},\"finish_reason\":\"length\"}]}\n\ndata: [DONE]\n\n",
        "data: {\"choices\":[{\"delta\":{\"content\":\"click 51\"}}]}\n\n",
    ] {
        let (base, _h) = serve("200 OK", body.to_string()).await;
        let e = collect("openrouter:x/y", "openrouter", base, "k").await.unwrap_err();
        assert!(e.is::<astropilot_core::providers::sse::CutOff>(), "{e}");
    }
}

#[tokio::test]
async fn claude_requests_fit_current_models() {
    let (base, h) = serve("200 OK", "data: {\"type\":\"message_stop\"}\n\n".to_string()).await;
    collect("anthropic:claude-haiku-5-5", "anthropic", base, "k").await.unwrap();
    let raw = h.await.unwrap();
    assert!(!raw.contains("temperature"), "current Claude models answer 400 to a temperature");
    assert!(raw.contains("\"effort\":\"low\""));
    assert!(raw.contains("cache_control"));
}

#[tokio::test]
async fn refusals_are_errors() {
    let (base, _h) = serve("200 OK", "data: {\"type\":\"message_delta\",\"delta\":{\"stop_reason\":\"refusal\"}}\n\n".to_string()).await;
    assert!(collect("anthropic:claude-haiku-5-5", "anthropic", base, "k").await.unwrap_err().to_string().contains("declined"));
}
