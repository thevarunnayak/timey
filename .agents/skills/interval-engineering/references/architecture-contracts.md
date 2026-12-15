# Engineering Architecture & Contracts

## Module Boundaries

### Frontend (`src/`)

- `src/app/`: Root shell, navigation router/views, theme synchronization, onboarding gate, error boundary.
- `src/components/`: Reusable, domain-agnostic UI primitives (`Button`, `Slider`, `Switch`, `Card`, `Modal`, `Select`, `NumericInput`).
- `src/features/`: Domain-specific views and hooks (`timer/`, `alarm/`, `profiles/`, `settings/`, `floating-window/`, `onboarding/`, `about/`).
- `src/services/`: Typed IPC boundary (`tauriClient.ts`) wrapping `@tauri-apps/api` commands and event listeners, plus pure domain helpers (`formatTime.ts`, `validation.ts`).
- `src/stores/`: Zustand stores holding synchronized UI mirrors of backend state (`timerStore.ts`, `settingsStore.ts`, `navigationStore.ts`).
- `src/types/`: Canonical TypeScript interfaces matching Rust `#[serde(rename_all = "camelCase")]` payloads.

### Backend (`src-tauri/src/`)

- `timer/`: Authoritative state machine (`Idle`, `Running`, `Paused`, `Alarm`, `Stopped`), monotonic deadline scheduler, sleep/wake recovery calculator.
- `alarm/`: Audio synthesis/decoding via `rodio`, built-in chime generation/playback, custom audio validation, duration enforcement, duplicate-playback guard.
- `persistence/`: Atomic JSON read/write to OS `AppConfig`/`AppData` directories, schema versioning, corruption backup & safe-default recovery.
- `tray/`: Tauri 2 `TrayIconBuilder` + dynamic `MenuBuilder` reflecting timer state and sound toggle.
- `notifications/`: Native OS notification dispatch with permission fallback and deduplication.
- `windows/`: Main and floating mini-timer lifecycle, close-to-tray interception, position persistence.
- `platform/`: Global shortcut registration, autostart management, OS-specific notes/helpers.
- `commands/`: Thin `#[tauri::command]` handlers exposed to the frontend.

## Contract Alignment Rules

1. Every Rust struct/enum serialized across Tauri IPC MUST use `#[serde(rename_all = "camelCase")]` and match `src/types/` field-for-field.
2. Time durations across IPC use integer milliseconds (`u64`) or seconds (`u32`) explicitly named with units (`durationMs`, `remainingMs`, `alarmDurationSecs`).
3. Wall-clock timestamps for persistence/recovery use Unix epoch milliseconds (`i64` / `u64`); active countdown math uses `std::time::Instant` (monotonic).
4. State-mutating commands return the updated authoritative snapshot (`TimerSnapshot`) or `Result<T, CommandError>` so UI state reconciles immediately without waiting for the next tick event.
