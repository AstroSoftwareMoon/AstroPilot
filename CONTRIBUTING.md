# Contributing · Contribuir

Thanks for helping! / ¡Gracias por ayudar!

1. `cargo fmt --all`, `cargo clippy --workspace --all-targets -- -D warnings` and `cargo test --workspace` must pass. Tests run offline and never post real input: use `DemoScreen`/`DemoExecutor` or the `--fake` flag.
2. **Both languages.** Every user-facing text goes in English and Spanish: `apps/desktop/ui/i18n.js` for the app, `Lang::t(en, es)` in Rust, and `"English / Español"` for messages from the core (the UI shows the active half).
3. **Safety first.** A change that can make AstroPilot act needs a test showing the safety gate still refuses or asks where it should (`crates/astropilot-core/src/safety.rs`). New instant commands need tests for phrases that must *not* match.
4. Keep the Astro look: tokens and components live in `apps/desktop/ui/styles.css`.

---

1. Deben pasar `cargo fmt --all`, `cargo clippy --workspace --all-targets -- -D warnings` y `cargo test --workspace`. Los tests no usan red ni envían entrada real.
2. **Los dos idiomas.** Todo texto visible va en español e inglés.
3. **La seguridad primero.** Cualquier cambio que pueda hacer actuar a AstroPilot necesita un test que demuestre que la puerta de seguridad sigue rechazando o preguntando donde debe.
4. Mantén el estilo Astro (`apps/desktop/ui/styles.css`).
