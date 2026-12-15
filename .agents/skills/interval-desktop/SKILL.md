---
name: interval-desktop
description: >-
  Governs Tauri 2, Rust backend systems, OS integrations (tray, notifications, windows,
  audio, global shortcuts, autostart, sleep/wake, persistence), and security capabilities
  for Interval. Invoke before modifying src-tauri/, capabilities, or native OS integrations.
---

# Interval Desktop Skill

All desktop integrations MUST use **Tauri v2** APIs and safe, idiomatic Rust. Never use deprecated Tauri v1 APIs (`tauri::SystemTray`, `api::dialog`, `allowlist`).

## Authoritative Architecture Rules

1. **Rust Owns the Timer**:
   - Use `std::time::Instant` (monotonic) for countdown deadlines and drift-free ticks, paired with `chrono`/epoch ms wall-clock timestamps persisted to disk for sleep/wake and restart recovery.
   - Maintain a single authoritative `TimerManager` protected by safe synchronization (`tokio::sync::Mutex` or `std::sync::Mutex` + generation token / `CancellationToken` / `watch` channel) so only one active timer loop runs at any time.
2. **Background & Lifecycle Integrity**:
   - Intercept `WindowEvent::CloseRequested` on the `main` window: when `closeToTray` is enabled, call `api.prevent_close()` and `window.hide()`.
   - Explicit `Quit` from the tray or shortcut stops active alarms, persists state cleanly, and calls `app.exit(0)`.
   - Never promise timer operation during OS sleep or forced `SIGKILL`/Task Manager termination; recover cleanly upon wake/relaunch using the user's configured policy.
3. **System Tray (`tauri::tray`)**:
   - Single tray instance (`TrayIconBuilder::with_id("main-tray")`) preventing duplicates.
   - Menu dynamically reflects timer state (`Start` / `Pause` / `Resume` / `Restart` / `Skip` / `Stop` / `Toggle Sound` / `Show Interval` / `Quit`).
4. **Audio Alarm Engine (`rodio`)**:
   - Package all built-in sounds (`Gentle`, `Classic`, `Digital`, `Soft Bell`) locally (or deterministic embedded WAV bytes) with zero remote URLs.
   - Enforce configured `alarmDurationSecs`, support instant manual dismissal via an active sink stop handle, clamp volume (`0.0..=1.0`), validate imported local audio extensions & decodability, and guard against overlapping alarms.
5. **Dual-Window Sync**:
   - `main` and `floating` windows subscribe to the same Rust `timer:state` events and call the same Tauri commands. Never instantiate a second timer engine for the floating window.
6. **Least-Privilege Security**:
   - Keep `src-tauri/capabilities/` minimal and explicitly scoped to `main` and `floating` window labels.
   - Never expose arbitrary filesystem or shell access. Custom sound import uses native file picker (`dialog`) and copies or validates a read-only audio path safely inside Rust.

## Reference Guides

- [Tauri 2 & OS Platform Notes](./references/platform-notes.md)
- [Capabilities & Security Baseline](./references/capabilities-security.md)
