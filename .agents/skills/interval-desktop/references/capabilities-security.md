# Capabilities & Security Baseline

## Tauri 2 Capabilities (`src-tauri/capabilities/default.json`)

- Scope `windows` explicitly to `["main", "floating"]`.
- Only grant required permissions:
  - `core:default`
  - `core:window:allow-show`, `core:window:allow-hide`, `core:window:allow-set-focus`, `core:window:allow-set-always-on-top`, `core:window:allow-set-size`, `core:window:allow-set-position`, `core:window:allow-start-dragging`, `core:window:allow-is-visible`
  - `notification:default`
  - `autostart:default`
  - `global-shortcut:default`
  - `dialog:allow-open` (used strictly for local audio file selection)
- **Do NOT enable** `shell:allow-execute`, unrestricted `fs:allow-read-file` on `$HOME/**`, or `withGlobalTauri` unless strictly required.
- **CSP (`tauri.conf.json`)**: Strict Content-Security-Policy blocking remote scripts, remote media, and inline eval (`default-src 'self'; script-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' asset: data:; media-src 'self' asset: data:`).

## Custom Sound Import Safety

- Accept only supported audio extensions (`.wav`, `.mp3`, `.ogg`, `.flac`, `.m4a`—matching compiled `rodio`/`symphonia` decoders).
- Enforce reasonable max file size (e.g., 25 MB) before attempting decode.
- Validate file magic/decodability in Rust before persisting the custom sound entry.
- Copy validated custom audio into `app_data_dir()/sounds/` with sanitized filenames, or store verified paths safely so deleted external files degrade cleanly to the built-in fallback sound.
