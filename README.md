<p align="center">
  <img src="docs/assets/banner.png" alt="AstroPilot — talk or type, it clicks. Voice and screen agent made in Rust, in English and Spanish." width="100%">
</p>

<p align="center">
  <a href="https://github.com/AstroSoftwareMoon/AstroPilot/actions/workflows/ci.yml"><img alt="CI" src="https://github.com/AstroSoftwareMoon/AstroPilot/actions/workflows/ci.yml/badge.svg"></a>
  <img alt="Made in Rust" src="https://img.shields.io/badge/made%20in-Rust%20🦀-black">
  <img alt="License MIT" src="https://img.shields.io/badge/license-MIT-black">
  <img alt="English and Spanish" src="https://img.shields.io/badge/English%20·%20Español-black">
  <img alt="macOS, Windows, Linux" src="https://img.shields.io/badge/macOS%20·%20Windows%20·%20Linux-black">
  <img alt="Tests" src="https://img.shields.io/badge/tests-45%20passing-2ea44f">
  <img alt="Telemetry" src="https://img.shields.io/badge/telemetry-zero-black">
</p>

<h3 align="center">Talk or type, it clicks. A voice and screen agent for any AI model — made in Rust.<br>Habla o escribe, y hace clic. Un agente de voz y pantalla para cualquier modelo de IA — hecho en Rust.</h3>

<p align="center"><a href="#english">🇬🇧 English</a> · <a href="#español">🇪🇸 Español</a></p>

---

<a id="english"></a>

# 🇬🇧 English

**AstroPilot** sees your screen and does what you ask — clicks, types, scrolls, opens apps — with any AI model: OpenAI, Anthropic, Gemini, OpenRouter, Groq, DeepSeek, Mistral, xAI, or a model on your own computer (Ollama, LM Studio, llama.cpp, vLLM). Simple commands like *"scroll down"*, *"next tab"* or *"abre Safari"* need no model at all and run in about a millisecond.

It is **written entirely in Rust** 🦀: the brain, the safety gate, screen capture, input, the command line and the desktop app (Tauri 2). One small native app per platform, no Python, no Electron, no runtime to install. It speaks **English and Spanish** — the interface, the instant commands and the safety rules understand both.

AstroPilot is an independent Rust re-imagining of the ideas in [Freefall](https://github.com/walidboulanouar/freefall) (MIT), rebuilt from scratch, in the visual style of the Astro family ([AstroFact](https://github.com/AstroSoftwareMoon/AstroFact)).

<p align="center"><img src="docs/assets/app-pilot.png" alt="AstroPilot main window: the ask box, the four modes, cards for model, mode, safety gate and tasks, and a live run that searched for Ada with each command and its timing." width="100%"></p>

## ✨ What's better

| | AstroPilot |
|---|---|
| 🦀 **One language: Rust** | Brain, gate, capture, input, CLI and app in one Cargo workspace. Starts instantly, uses little memory, no Python environment to break. |
| 🇪🇸 **Truly bilingual** | Full English/Spanish UI, onboarding and CLI. Instant commands and the safety gate understand *"baja un poco"*, *"pestaña anterior"*, *"Enviar"*, *"Eliminar"*, *"Finalizar compra"*, *"contraseña"*. |
| ⚡ **Instant commands + routines** | 40+ phrases in both languages run with no model. Any finished task can be **saved as a routine** and replayed in milliseconds by name or trigger phrase ("buenos días"). |
| 🔁 **Model fallback chain** | If your model fails or is down, the next one takes over automatically. |
| 🛡️ **Bilingual safety gate** | Protected apps (password managers are never touched), hard-deny of destructive shell commands (`rm -rf ~`, `mkfs`, `curl … \| sh`, `format c:`), always-ask for quitting/closing, ask-first for send/delete/pay/credentials. No answer means no. |
| 👀 **Smart waiting** | After acting, it waits until the screen **actually changes** (difference hash) instead of sleeping a fixed time. |
| 🔒 **Secrets scrubbed** | API keys, tokens, card numbers (Luhn) and IBANs are removed from logs and errors; typing one asks first. Keys live in the OS keychain. |
| ⬆️ **Update notices** | The app checks GitHub releases and tells you — banner, tray and system notification — when a new version is out. Skippable, can be turned off. |
| 🤖 **MCP server** | `astropilot mcp` lets Claude Code, Codex or Cursor see the screen and act through the same gate. |

## ⬇️ Downloads

Every release is on the [Releases page](https://github.com/AstroSoftwareMoon/AstroPilot/releases/latest), with `SHA256SUMS.txt`.

| | Platform | File |
|---|---|---|
| 🍎 | **macOS** 11+ (Apple Silicon and Intel) | `AstroPilot_x.y.z_universal.dmg` |
| 🪟 | **Windows** 10/11 | `AstroPilot_x.y.z_x64-setup.exe` or `.msi` |
| 🐧 | **Linux** x86_64 (X11; Ubuntu 24.04+, Fedora 40+ or similar) | `.AppImage`, `.deb`, `.rpm` |
| ⌨️ | **CLI only** | `astropilot-cli-x.y.z-<target>.tar.gz` / `.zip` |

Builds may be **unsigned** for now: see [docs/RELEASES.md](docs/RELEASES.md) for how to open and verify them. When a newer version is published, AstroPilot tells you.

From source (Rust 1.88+):

```bash
git clone https://github.com/AstroSoftwareMoon/AstroPilot && cd AstroPilot
cargo run -p astropilot-cli -- demo          # offline demo, no key
cargo run -p astropilot-desktop              # the desktop app (Linux: see "Development")
```

## 🚀 First run

<p align="center">
  <img src="docs/assets/app-onboarding.png" alt="Onboarding, step 1: welcome, with English and Español to choose from." width="49%">
  <img src="docs/assets/app-demo.png" alt="Onboarding, step 2: See it work first. The offline demo planned four commands and posted nothing." width="49%">
</p>

1. Pick **English** or **Español**.
2. **See it work first**: an offline demo on a simulated desktop. No key, no network, nothing captured.
3. Pick a model and paste its key (saved in your OS keychain) — or a local model, or keep the Demo.
4. Read exactly what leaves your computer, and to whom.
5. Learn the one rule: **Esc twice stops everything.**

Then hold the shortcut (**Ctrl/⌘ + Shift + Space**) and talk, or type in the window.

## 🕹️ Four modes

| Mode | What it does | Your pointer |
|---|---|---|
| **Dry-run** (default) | Plans and shows every command. Posts nothing. | untouched |
| **Background** | Acts with real input, then puts your pointer back exactly where it was. | returns |
| **Drive** | Your real mouse and keyboard, like a person. Must be allowed once in Settings. Moving the mouse takes over. | moves |
| **Guide** | Explains, points, circles and draws arrows on screen. Never clicks or types. | untouched |

<p align="center"><img src="docs/assets/app-confirm.png" alt="A confirmation pill at the bottom of the window: press ctrl+w, closes a window or tab, with a 28-second countdown, Cancel and Allow." width="100%"></p>

Anything that sends, deletes, pays or enters credentials shows a **confirmation pill** with a countdown. No answer means no.

## ⚡ Instant commands — no model, about 1 ms

| English | Español | Runs |
|---|---|---|
| scroll down / up [N], a bit, a lot | baja / sube [N], un poco, mucho, desplázate hacia abajo | `scroll` at the pointer |
| page down, scroll down two pages | página abajo, baja dos páginas, media página | `scroll` by pages |
| next tab, previous tab | siguiente pestaña, pestaña anterior | `press ctrl+tab` … |
| zoom in / out | acerca / aleja, amplía / reduce | `press ⌘/ctrl + = / -` |
| go back, reload, new tab, find, close tab | atrás, recarga, nueva pestaña, buscar en la página, cierra la pestaña | browser shortcut |
| undo, redo, copy, paste, cut, select all, save | deshacer, rehacer, copiar, pegar, cortar, seleccionar todo, guardar | shortcut |
| press cmd+t | pulsa ctrl+t, presiona intro | `press …` |
| click, double click, right click | clic, doble clic, clic derecho | at the pointer |
| type hello | escribe hola | `type "hello"` |
| open Safari, open github.com/trending | abre Safari, abre github.com | `open "…"` |
| again, a little more | otra vez, un poco más | repeats the last scroll |

Phrases that read like a task (*"open Mail and write to Ana"*, *"abre Mail y escribe a Ana"*) go to the model. Try it: `astropilot instant "baja un poco"`.

## 🔁 Routines

<p align="center">
  <img src="docs/assets/app-history.png" alt="History: each task with its commands, outcome, mode and time, and a Save as routine button." width="49%">
  <img src="docs/assets/app-routines.png" alt="Routines: Find Ada, with trigger phrases find ada and busca a Ada, and its four commands." width="49%">
</p>

Every task is kept in **History** with the exact lines it ran. **Save as routine**, give it a name and trigger phrases in any language, and next time it runs with no model, in milliseconds.

## ⚙️ How it works

<p align="center"><img src="docs/assets/how-it-works-en.png" alt="How it works: you and the screen feed instant commands or the planner model; every line passes the safety gate before the executor acts; AstroPilot waits until the screen changes and looks again. Esc twice stops everything." width="100%"></p>

The planner writes **one command per line**, and each line runs the moment it is complete — the first click happens while the model is still writing the second.

```
move X Y               click X Y "label" [right|middle] [x2]     double X Y "label"
drag X1 Y1 X2 Y2       scroll X Y DX DY                          type "text"
press KEY[+KEY]        hold KEY | release KEY | hold mouse | release mouse
wait MS                open "App" | open "https://…" | open "~/Downloads"
confirm "why"          say "reply"        note "fact"            done "summary"
point X Y "label"      circle X Y R       arrow X1 Y1 X2 Y2      highlight X Y W H   clear
```

The parser is forgiving with what models really write: bullets, numbering, backticks, `click(10, 20)`, smart quotes.

## 🧠 Any model

| Provider string | Uses |
|---|---|
| `openai:<model>` | OpenAI, streamed |
| `anthropic:<model>` | Anthropic Messages API, streamed |
| `gemini:<model>` | Google Gemini, streamed |
| `openrouter:<vendor/model>` | any model on OpenRouter |
| `groq:` `deepseek:` `mistral:` `xai:` `together:` | their OpenAI-compatible APIs |
| `ollama:` `lmstudio:` `llamacpp:` `vllm:` `openai-compatible:` | on your computer or server, no key |
| `demo` | scripted and offline |

<p align="center"><img src="docs/assets/app-models.png" alt="Models and keys: planner model, fallback models, speech to text, and one row per provider with its key status." width="100%"></p>

Keys are read from the OS keychain (app) or the environment (`OPENAI_API_KEY`, `ANTHROPIC_API_KEY`, `GEMINI_API_KEY`, `OPENROUTER_API_KEY`, …). They are never written to files or logs. **Speech to text**: `openai:`, `groq:`, or `local:` for a whisper.cpp server on 127.0.0.1 so your voice never leaves the machine.

## ⌨️ Command line

<p align="center"><img src="docs/assets/cli.png" alt="Terminal: astropilot demo searching for Jev; astropilot instant baja un poco mapped to a scroll; and a run that asks before pressing ctrl+w." width="85%"></p>

```bash
astropilot demo                                   # offline demo, no key
astropilot run "search for Jev in the directory"  # dry-run by default
astropilot run --live --provider anthropic:claude-haiku-5-5 "open github.com and star AstroPilot"
astropilot run --mode guide "how do I turn on dark mode?"
astropilot run --fallback ollama:qwen2.5vl:7b --provider openrouter:google/gemini-3.1-flash-lite "…"
astropilot --lang es run "baja un poco"
astropilot run --voice-file hola.wav               # speech to text, then the task
astropilot instant "pestaña anterior"             # how a phrase is understood
astropilot routines add "morning" --line 'open "Mail"' --line 'press cmd+1' --trigger "buenos días"
astropilot doctor [--ping]                         # what is missing, in plain words
astropilot replay                                  # timing table of the last run
astropilot update                                  # is there a newer version on GitHub?
```

## 🤖 Use it from other agents (MCP)

```bash
claude mcp add astropilot -- astropilot mcp
```

Tools: `astropilot_observe`, `astropilot_run_task`, `astropilot_task_status`, `astropilot_tasks`, `astropilot_act`, `astropilot_instant`, `astropilot_stop`, `astropilot_set_mode`. Everything goes through the same safety gate; anything that would need a confirmation is refused over MCP, and Drive must be allowed in the config.

## 🛡️ Safety and privacy

- **Esc twice** within a second stops everything; held keys are released. In Drive and Dry-run, moving the mouse or typing takes over. If AstroPilot cannot listen for Esc, it refuses to act.
- **Asks first** before sending, deleting, paying and credentials — in English and Spanish. Quitting apps, closing windows and anything sent to a terminal **always** ask, even with confirmations off.
- **Never acts** in password managers (1Password, Bitwarden, KeePass, Keychain…) or apps you protect; can be limited to a list of allowed apps.
- **What leaves your computer:** while a task runs, a downscaled screenshot and the text of your request go to the model you picked — nothing else. With a local model, nothing leaves. **No telemetry.** Timing logs stay on your computer.

<p align="center"><img src="docs/assets/app-settings.png" alt="Settings: language, theme, shortcut, instant commands, safety switches, protected apps, limits and update notices." width="100%"></p>

## 🧑‍💻 Development

```
crates/astropilot-core   brain: grammar, instant commands, safety gate, providers, agent loop, routines, updates
crates/astropilot-os     screen capture (xcap), input (enigo), Esc-twice watchdog, app in front
crates/astropilot-cli    the `astropilot` command and the MCP server
apps/desktop             Tauri 2 app: src-tauri (Rust) + ui (plain HTML/CSS/JS, no build step)
```

```bash
cargo test --workspace            # 45 tests, offline, no real input
cargo clippy --workspace --all-targets -- -D warnings
cargo run -p astropilot-desktop   # Linux needs: libwebkit2gtk-4.1-dev libsoup-3.0-dev libayatana-appindicator3-dev libxdo-dev libdbus-1-dev
```

Releases: `scripts/version.sh 0.2.0`, commit, `git tag v0.2.0 && git push --follow-tags`. The [release workflow](.github/workflows/release.yml) builds every platform, and running apps show the update notice.

## 🗺️ Roadmap

- Accessibility-tree targeting (click elements by name, not pixels) on macOS and Windows.
- On-device speech to text bundled in the app; wake word.
- Live full-duplex voice mode.
- Signed and notarized builds.

## 📄 License

MIT — see [LICENSE](LICENSE). Inspired by [Freefall](https://github.com/walidboulanouar/freefall) (MIT); no code was copied.

---

<a id="español"></a>

# 🇪🇸 Español

**AstroPilot** ve tu pantalla y hace lo que le pides — clics, escribir, desplazarse, abrir apps — con cualquier modelo de IA: OpenAI, Anthropic, Gemini, OpenRouter, Groq, DeepSeek, Mistral, xAI, o un modelo en tu propio equipo (Ollama, LM Studio, llama.cpp, vLLM). Las órdenes sencillas como *"baja un poco"*, *"siguiente pestaña"* o *"abre Safari"* no necesitan modelo y se ejecutan en un milisegundo.

Está **hecho íntegramente en Rust** 🦀: el cerebro, la puerta de seguridad, la captura de pantalla, la entrada, la línea de comandos y la app de escritorio (Tauri 2). Una app nativa y ligera por plataforma, sin Python, sin Electron, sin nada que instalar aparte. Habla **español e inglés**: la interfaz, los comandos instantáneos y las reglas de seguridad entienden los dos.

AstroPilot es una reinterpretación independiente en Rust de las ideas de [Freefall](https://github.com/walidboulanouar/freefall) (MIT), escrita desde cero, con el estilo visual de la familia Astro ([AstroFact](https://github.com/AstroSoftwareMoon/AstroFact)).

<p align="center"><img src="docs/assets/app-es-routine.png" alt="AstroPilot en español: ¿Qué hago?, los modos Simulación, Segundo plano, Conducir y Guía, y una ejecución en directo de la rutina Find Ada, lanzada con la frase busca a Ada sin modelo." width="100%"></p>

## ✨ Qué lo hace mejor

| | AstroPilot |
|---|---|
| 🦀 **Un solo lenguaje: Rust** | Cerebro, puerta de seguridad, captura, entrada, CLI y app en un único workspace de Cargo. Arranca al instante, consume poca memoria y no hay entorno de Python que se rompa. |
| 🇪🇸 **Bilingüe de verdad** | Interfaz, bienvenida y CLI completas en español e inglés. Los comandos instantáneos y la seguridad entienden *"baja un poco"*, *"pestaña anterior"*, *"Enviar"*, *"Eliminar"*, *"Finalizar compra"*, *"contraseña"*. |
| ⚡ **Comandos instantáneos + rutinas** | Más de 40 frases en los dos idiomas sin modelo. Cualquier tarea terminada se puede **guardar como rutina** y repetir en milisegundos por su nombre o una frase ("buenos días"). |
| 🔁 **Modelos de reserva** | Si tu modelo falla o está caído, el siguiente toma el relevo solo. |
| 🛡️ **Puerta de seguridad bilingüe** | Apps protegidas (los gestores de contraseñas nunca se tocan), bloqueo de comandos destructivos (`rm -rf ~`, `mkfs`, `curl … \| sh`, `format c:`), salir y cerrar siempre preguntan, enviar/borrar/pagar/credenciales preguntan antes. Sin respuesta es que no. |
| 👀 **Espera inteligente** | Tras actuar, espera a que la pantalla **cambie de verdad** (hash de diferencias) en lugar de esperar un tiempo fijo. |
| 🔒 **Secretos limpiados** | Claves, tokens, tarjetas (Luhn) e IBAN se eliminan de registros y errores; escribir uno pide confirmación. Las claves se guardan en el llavero del sistema. |
| ⬆️ **Aviso de actualizaciones** | La app consulta las versiones de GitHub y te avisa — banner, bandeja y notificación del sistema — cuando sale una nueva. Se puede omitir o desactivar. |
| 🤖 **Servidor MCP** | `astropilot mcp` deja que Claude Code, Codex o Cursor vean la pantalla y actúen con la misma puerta de seguridad. |

## ⬇️ Descargas

Todas las versiones están en [Releases](https://github.com/AstroSoftwareMoon/AstroPilot/releases/latest), con `SHA256SUMS.txt`.

| | Plataforma | Archivo |
|---|---|---|
| 🍎 | **macOS** 11+ (Apple Silicon e Intel) | `AstroPilot_x.y.z_universal.dmg` |
| 🪟 | **Windows** 10/11 | `AstroPilot_x.y.z_x64-setup.exe` o `.msi` |
| 🐧 | **Linux** x86_64 (X11; Ubuntu 24.04+, Fedora 40+ o similar) | `.AppImage`, `.deb`, `.rpm` |
| ⌨️ | **Solo CLI** | `astropilot-cli-x.y.z-<target>.tar.gz` / `.zip` |

Por ahora los binarios pueden ir **sin firmar**: mira [docs/RELEASES.md](docs/RELEASES.md) para abrirlos y verificarlos. Cuando se publique una versión nueva, AstroPilot te avisará.

<p align="center"><img src="docs/assets/app-es-guide.png" alt="Modo Guía en español: AstroPilot explica Escribe en el campo de búsqueda y pulsa Buscar y señala dónde, sin hacer clic." width="100%"></p>

## 🚀 Primeros pasos

1. Elige **Español** o **English**.
2. **Míralo funcionar primero**: una demo sin conexión en un escritorio simulado. Sin clave, sin red, sin capturar nada.
3. Elige un modelo y pega su clave (se guarda en el llavero del sistema) — o un modelo local, o sigue con la Demo.
4. Lee exactamente qué sale de tu equipo y hacia quién.
5. Aprende la regla: **Esc dos veces lo detiene todo.**

Después mantén el atajo (**Ctrl/⌘ + Mayús + Espacio**) y habla, o escribe en la ventana.

## 🕹️ Cuatro modos

| Modo | Qué hace | Tu puntero |
|---|---|---|
| **Simulación** (por defecto) | Planifica y muestra cada orden. No envía nada. | intacto |
| **Segundo plano** | Actúa con entrada real y devuelve tu puntero exactamente a su sitio. | vuelve |
| **Conducir** | Tu ratón y teclado reales, como una persona. Hay que permitirlo una vez en Ajustes. Mover el ratón toma el control. | se mueve |
| **Guía** | Explica, señala, rodea y dibuja flechas en pantalla. Nunca hace clic ni escribe. | intacto |

Todo lo que envía, borra, paga o introduce credenciales muestra una **píldora de confirmación** con cuenta atrás. Sin respuesta es que no.

## ⚡ Comandos instantáneos — sin modelo, ~1 ms

| Español | English | Ejecuta |
|---|---|---|
| baja / sube [N], un poco, mucho, desplázate hacia abajo | scroll down / up [N], a bit, a lot | `scroll` en el puntero |
| página abajo, baja dos páginas, media página | page down, scroll down two pages | `scroll` por páginas |
| siguiente pestaña, pestaña anterior | next tab, previous tab | `press ctrl+tab` … |
| acerca / aleja, amplía / reduce | zoom in / out | `press ⌘/ctrl + = / -` |
| atrás, recarga, nueva pestaña, buscar en la página, cierra la pestaña | go back, reload, new tab, find, close tab | atajo del navegador |
| deshacer, rehacer, copiar, pegar, cortar, seleccionar todo, guardar | undo, redo, copy, paste, cut, select all, save | atajo |
| pulsa ctrl+t, presiona intro | press cmd+t | `press …` |
| clic, doble clic, clic derecho | click, double click, right click | en el puntero |
| escribe hola | type hello | `type "hola"` |
| abre Safari, abre github.com | open Safari, open github.com/trending | `open "…"` |
| otra vez, un poco más | again, a little more | repite el último desplazamiento |

Lo que suena a tarea (*"abre Mail y escribe a Ana"*) va al modelo. Pruébalo: `astropilot --lang es instant "baja un poco"`.

## 🔁 Rutinas

Cada tarea queda en el **Historial** con las líneas exactas que ejecutó. Pulsa **Guardar como rutina**, ponle nombre y frases de activación en cualquier idioma, y la próxima vez se ejecuta sin modelo, en milisegundos.

<p align="center"><img src="docs/assets/app-save-routine.png" alt="Guardar como rutina: las cuatro órdenes, el nombre de la rutina y las frases de activación." width="80%"></p>

## ⚙️ Cómo funciona

<p align="center"><img src="docs/assets/how-it-works-es.png" alt="Cómo funciona: tú y la pantalla alimentan los comandos instantáneos o el modelo planificador; cada línea pasa la puerta de seguridad antes de que el ejecutor actúe; AstroPilot espera a que la pantalla cambie y vuelve a mirar. Esc dos veces lo detiene todo." width="100%"></p>

El modelo escribe **una orden por línea** y cada línea se ejecuta en cuanto está completa: el primer clic ocurre mientras el modelo aún escribe el segundo. La gramática completa está en la sección en inglés de arriba; los verbos de las órdenes son siempre en inglés, y los textos de `say` y `done` salen en tu idioma.

## 🧠 Cualquier modelo

`openai:`, `anthropic:`, `gemini:`, `openrouter:`, `groq:`, `deepseek:`, `mistral:`, `xai:`, `together:`, y en tu equipo `ollama:`, `lmstudio:`, `llamacpp:`, `vllm:`, `openai-compatible:`. Las claves salen del llavero del sistema (app) o del entorno (`OPENAI_API_KEY`, `ANTHROPIC_API_KEY`…), y nunca se escriben en archivos ni registros. **Voz a texto**: `openai:`, `groq:` o `local:` para un servidor whisper.cpp en 127.0.0.1, así tu voz no sale del equipo.

## ⌨️ Línea de comandos

```bash
astropilot --lang es demo "busca Jev en el directorio"   # demo sin conexión
astropilot --lang es run "busca a Ana en el directorio"  # simulación por defecto
astropilot --lang es run --live "abre github.com"         # actúa de verdad (pregunta antes)
astropilot --lang es run --mode guide "¿cómo activo el modo oscuro?"
astropilot --lang es doctor                               # qué falta, en palabras claras
astropilot --lang es update                               # ¿hay versión nueva en GitHub?
```

O fija el idioma con `ASTROPILOT_LANG=es`, `lang = "es"` en `config.toml`, o el idioma de tu sistema.

## 🤖 Desde otros agentes (MCP)

```bash
claude mcp add astropilot -- astropilot mcp
```

Todo pasa por la misma puerta de seguridad; lo que necesitaría confirmación se rechaza por MCP, y el modo Conducir debe permitirse en la configuración.

## 🛡️ Seguridad y privacidad

- **Esc dos veces** en un segundo lo detiene todo y suelta las teclas pulsadas. En Conducir y Simulación, mover el ratón o escribir toma el control. Si AstroPilot no puede escuchar Esc, se niega a actuar.
- **Pregunta antes** de enviar, borrar, pagar o introducir credenciales, en español e inglés. Salir de apps, cerrar ventanas y cualquier cosa enviada a una terminal preguntan **siempre**, aunque desactives las confirmaciones.
- **Nunca actúa** en gestores de contraseñas ni en las apps que protejas; puedes limitarlo a una lista de apps permitidas.
- **Qué sale de tu equipo:** mientras dura una tarea, una captura reducida y el texto de tu petición van al modelo que elegiste, nada más. Con un modelo local, no sale nada. **Cero telemetría.** Los registros de tiempos se quedan en tu equipo.

## 🧑‍💻 Desarrollo

```bash
cargo test --workspace            # 45 tests, sin red y sin entrada real
cargo run -p astropilot-cli -- demo
cargo run -p astropilot-desktop
```

Para publicar: `scripts/version.sh 0.2.0`, commit, `git tag v0.2.0 && git push --follow-tags`. El [workflow de publicación](.github/workflows/release.yml) compila todas las plataformas, y las apps instaladas muestran el aviso de nueva versión.

## 📄 Licencia

MIT — ver [LICENSE](LICENSE). Inspirado en [Freefall](https://github.com/walidboulanouar/freefall) (MIT); no se ha copiado código.
