# Releases · Publicaciones

## English

### Publishing a version

```bash
scripts/version.sh 0.2.0
git commit -am "v0.2.0"
git tag v0.2.0
git push --follow-tags
```

Or, without a terminal: GitHub › **Actions › Release › Run workflow**, pick the branch and type `v0.2.0`; the workflow creates the tag itself.

The [release workflow](../.github/workflows/release.yml) then builds the desktop app for macOS (universal `.dmg`), Windows (`-setup.exe`, `.msi`) and Linux (`.AppImage`, `.deb`, `.rpm`), the `astropilot` CLI for four targets, uploads `SHA256SUMS.txt` and publishes the release. Tags with a dash (`v0.3.0-beta.1`) are published as pre-releases.

### How users hear about it

The desktop app asks `api.github.com/repos/AstroSoftwareMoon/AstroPilot/releases` a few seconds after it starts and every 6 hours. When a newer version exists it shows a banner (Download · What's new · Skip this version), changes the tray item to "Update to vX" and sends one system notification. The CLI prints a one-line notice at most once a day after `run` and `doctor`, and `astropilot update` checks on demand. Only a plain GET is sent; turn it off with `check_updates = false`. Beta versions are only offered with `include_prereleases = true`.

### Opening unsigned builds

- **macOS:** open the `.dmg`, drag AstroPilot to Applications, open it once; if macOS refuses, go to System Settings › Privacy & Security › **Open Anyway** (or right click › Open). Then allow **Screen Recording** and **Accessibility** for AstroPilot.
- **Windows:** SmartScreen may say "Windows protected your PC": **More info › Run anyway**.
- **Linux:** `chmod +x AstroPilot_*.AppImage && ./AstroPilot_*.AppImage`. X11 sessions are fully supported; on Wayland, screen capture goes through the desktop portal and input may be limited.

### Verifying

```bash
sha256sum -c SHA256SUMS.txt --ignore-missing
```

## Español

### Publicar una versión

```bash
scripts/version.sh 0.2.0
git commit -am "v0.2.0"
git tag v0.2.0
git push --follow-tags
```

O, sin terminal: GitHub › **Actions › Release › Run workflow**, elige la rama y escribe `v0.2.0`; el workflow crea la etiqueta él solo.

El [workflow de publicación](../.github/workflows/release.yml) compila la app para macOS (`.dmg` universal), Windows (`-setup.exe`, `.msi`) y Linux (`.AppImage`, `.deb`, `.rpm`), la CLI `astropilot` para cuatro plataformas, sube `SHA256SUMS.txt` y publica la versión. Las etiquetas con guion (`v0.3.0-beta.1`) se publican como pre-versiones.

### Cómo se entera la gente

La app consulta `api.github.com/repos/AstroSoftwareMoon/AstroPilot/releases` unos segundos después de abrirse y cada 6 horas. Si hay una versión más nueva muestra un banner (Descargar · Novedades · Omitir esta versión), cambia el menú de la bandeja a "Actualizar a vX" y envía una notificación del sistema. La CLI muestra un aviso como mucho una vez al día tras `run` y `doctor`, y `astropilot update` lo comprueba cuando quieras. Solo se envía un GET; se desactiva con `check_updates = false`. Las betas solo se ofrecen con `include_prereleases = true`.

### Abrir binarios sin firmar

- **macOS:** abre el `.dmg`, arrastra AstroPilot a Aplicaciones y ábrelo; si macOS lo bloquea, ve a Ajustes del Sistema › Privacidad y seguridad › **Abrir igualmente** (o clic derecho › Abrir). Después permite **Grabación de pantalla** y **Accesibilidad** para AstroPilot.
- **Windows:** SmartScreen puede decir "Windows protegió tu PC": **Más información › Ejecutar de todas formas**.
- **Linux:** `chmod +x AstroPilot_*.AppImage && ./AstroPilot_*.AppImage`. Las sesiones X11 funcionan por completo; en Wayland la captura pasa por el portal del escritorio y la entrada puede estar limitada.

### Verificar

```bash
sha256sum -c SHA256SUMS.txt --ignore-missing
```
