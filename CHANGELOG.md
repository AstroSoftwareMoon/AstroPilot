# Changelog

## 0.2.0 — 2026-12-31

**Upgrade from 0.1.0: several things there did not work on a real desktop.** / **Actualiza desde la 0.1.0: varias cosas no funcionaban en un escritorio real.**

New / Nuevo

- Acts on buttons, fields, links and menus by name through the accessibility tree on Linux, Windows and macOS. Background mode no longer moves the pointer. / Actúa sobre botones, campos, enlaces y menús por su nombre; en Segundo plano el puntero ya no se mueve.
- Hold the shortcut to talk from any app, tap it to type. Native microphone. / Mantén el atajo para hablar desde cualquier app, tócalo para escribir. Micrófono nativo.
- A floating pill with progress, Stop and the yes/no questions; it never takes the focus. / Una píldora flotante con el progreso, Parar y las preguntas, que no roba el foco.
- Notices when the Dock, a taskbar or another window covers a control, and presses the control itself instead. / Detecta si el Dock, la barra de tareas u otra ventana tapa un control, y pulsa el control directamente.
- The safety gate checks the real name of what is clicked. / La puerta de seguridad comprueba el nombre real de lo que se pulsa.
- Asks once per provider before the first screenshot. / Pregunta una vez por proveedor antes de la primera captura.
- Routines remember controls by name. "Save and test" for models. `astropilot look`, `run --voice`, `--share`, `--delay`. / Las rutinas recuerdan los controles por su nombre. "Guardar y probar" para los modelos.

Fixed / Corregido

- Requests to current Claude models failed (they reject `temperature`), and reasoning models ran out of tokens. / Fallaban las peticiones a los modelos Claude actuales y los modelos que razonan se quedaban sin tokens.
- Drive mode cancelled itself after its own clicks or while typing a long text. / El modo Conducir se cancelaba solo tras sus propios clics o al escribir un texto largo.
- AstroPilot's own window stayed in front and received the clicks and keys. / La ventana de AstroPilot se quedaba delante y recibía los clics y las teclas.
- Clicks landed in the wrong place on HiDPI Linux screens. / Los clics caían fuera de sitio en pantallas HiDPI de Linux.
- On Linux the overlay broke the app's windows; without a compositor it was a black sheet. / En Linux la capa transparente rompía las ventanas de la app; sin compositor era un rectángulo negro.
- Security: app names were passed to a shell on Windows, and `open` could run any program on Linux. Only installed apps can be opened now. / Seguridad: en Windows los nombres de apps pasaban por una consola y en Linux `open` podía ejecutar cualquier programa. Ahora solo se abren apps instaladas.
- A reply cut off in the middle could run half a command. / Una respuesta cortada podía ejecutar media orden.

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
