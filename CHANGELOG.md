# Changelog

## 0.1.0 — 2026-12-18

First version, made in Rust. / Primera versión, hecha en Rust.

- Desktop app (Tauri 2) for macOS, Windows and Linux: tray, global push-to-talk shortcut, companion overlay, onboarding with an offline demo, history, routines, models & keys (OS keychain), settings, English/Spanish UI.
- Four modes: Dry-run, Background (pointer put back), Drive, Guide.
- Streaming planner with line-by-line execution; providers: OpenAI, Anthropic, Gemini, OpenRouter, Groq, DeepSeek, Mistral, xAI, Together, Ollama, LM Studio, llama.cpp, vLLM, any OpenAI-compatible server, offline Demo; fallback chain.
- Bilingual instant commands and routines (no model).
- Bilingual safety gate, Esc-twice watchdog, take-over detection, secret scrubbing.
- Speech to text (OpenAI, Groq, local whisper.cpp).
- `astropilot` CLI and MCP server.
- New-version notice from GitHub releases (app banner, tray, notification; CLI notice).
