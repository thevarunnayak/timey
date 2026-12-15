# Security Architecture

Timey is built on a **least-privilege, offline-first** security model.

## 1. Tauri 2 Capabilities

- Permissions are defined in `src-tauri/capabilities/default.json` and scoped strictly to window labels `["main", "floating"]`.
- **Disabled by default**:
  - No `shell` execution permissions.
  - No unrestricted `fs` read/write across the filesystem.
  - No remote HTTP/WebSocket permissions in the frontend.
- `dialog:allow-open` is only used to pick a local audio file, which is then validated and copied by Rust.

## 2. Content Security Policy (CSP)

Configured in `src-tauri/tauri.conf.json`:

- Blocks remote script execution, remote media loading, and `<object>` embeds (`default-src 'self'`).
- All built-in icons, fonts, styles, and audio assets are bundled locally.

## 3. Custom Audio Import Hardening

- Allowed extensions: `.wav`, `.mp3`, `.ogg`, `.flac`.
- Maximum file size enforced (`25 MB`) before reading into memory.
- Decodability verified with `rodio::Decoder` prior to registering the sound.
- Copied into `app_data_dir()/sounds/` using generated UUID filenames to prevent path traversal.

## 4. Persistence & Secret Hygiene

- All user data is stored locally in OS standard application data directories (`AppConfig` / `AppData`), never in installation folders.
- Corrupted configuration files are backed up (`*.corrupt.bak`) rather than silently destroyed, and safe defaults are restored.
- Zero secrets, tokens, or signing keys are ever committed to Git.
