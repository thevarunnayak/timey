# Detailed Architecture & Contracts

## 1. Authoritative Timer Engine (`src-tauri/src/timer/`)

The Rust backend owns all timing state. JavaScript never runs an authoritative `setInterval` timer.

### State Machine

- **States**: `Idle`, `Running`, `Paused`, `Alarm`, `Stopped`.
- **Legal Transitions**:
  - `Idle | Stopped` -> `start()` -> `Running`
  - `Running` -> `pause()` -> `Paused` (captures `remainingMs` at monotonic instant)
  - `Paused` -> `resume()` -> `Running` (computes new monotonic deadline `now + remainingMs`)
  - `Idle | Running | Paused | Alarm | Stopped` -> `restart()` -> `Running` (stops active alarm, resets full `durationMs`)
  - `Running | Paused | Alarm` -> `stop()` -> `Stopped` (stops active alarm, resets remaining)
  - `Running | Paused | Alarm` -> `skip()` -> `Running` (dismisses alarm if active, increments cycle, starts fresh interval)
  - `Running | Paused | Alarm | Stopped` -> `reset()` -> `Idle` (stops active alarm, restores full configured duration)
  - `Running` (deadline reached) -> `Alarm` (plays alarm for `alarmDurationSecs`, fires notification; when `repeat == true`, the next interval countdown immediately starts running in parallel)
  - `Alarm` (alarm finished or `dismiss_alarm()`) -> `Running` (continuing the already-running next interval seamlessly, e.g. 20s left on a 30s interval after a 10s alarm) or `Stopped` (if `repeat == false`)

### Concurrency & Duplicate Task Prevention

- All state mutations acquire a single `Arc<Mutex<TimerCore>>`.
- Each active `Running` or `Alarm` phase receives a monotonically increasing `generation: u64`.
- The single background scheduler task wakes at `min(next_ui_tick, current_deadline)` (every 200ms while `Running`/`Alarm` for smooth display without busy-waiting, or sleeps indefinitely when `Idle`/`Paused`/`Stopped` via `tokio::sync::Notify`).
- Because only one scheduler task exists and verifies `generation`, duplicate background tasks and race conditions are structurally impossible.

### Sleep / Wake & Restart Recovery

- Active sessions persist `status`, `intervalDurationMs`, `remainingMs`, `startedAtEpochMs`, `lastUpdatedEpochMs`, `cycleCount`, and `activeProfileId`.
- While running in memory, a monotonic `Instant` jump relative to wall-clock (`SystemTime`) detects OS sleep (`wall_delta - monotonic_delta > SLEEP_THRESHOLD_MS`) OR restart recovery computes `elapsed_since_persist = now_epoch_ms - lastUpdatedEpochMs`.
- Recovery policies:
  1. `notify_once` (default): Transition cleanly without an alarm storm, emit a single missed-interval summary notification, and pause/idle or await user resume (or show missed count badge).
  2. `skip_missed`: Advance `cycleCount` across missed intervals modulo current interval and resume `Running` seamlessly.
  3. `restart_fresh`: Reset remaining to full `intervalDurationMs` and start fresh.

## 2. IPC Contract Summary

### Commands (`#[tauri::command]`)

- `get_timer_state() -> TimerSnapshot`
- `timer_start() -> TimerSnapshot`
- `timer_pause() -> TimerSnapshot`
- `timer_resume() -> TimerSnapshot`
- `timer_restart() -> TimerSnapshot`
- `timer_stop() -> TimerSnapshot`
- `timer_skip() -> TimerSnapshot`
- `timer_reset() -> TimerSnapshot`
- `dismiss_alarm() -> TimerSnapshot`
- `get_app_data() -> PersistedAppData`
- `update_settings(settings: AppSettings) -> PersistedAppData`
- `upsert_profile(profile: TimerProfile) -> PersistedAppData`
- `delete_profile(profile_id: String) -> PersistedAppData`
- `switch_profile(profile_id: String, force: bool) -> SwitchProfileResult`
- `preview_sound(sound_id: String, volume: u8) -> ()`
- `stop_sound_preview() -> ()`
- `import_custom_sound(source_path: String) -> CustomSound`
- `delete_custom_sound(sound_id: String) -> PersistedAppData`
- `reset_to_defaults() -> PersistedAppData`
- `toggle_floating_window(visible: Option<bool>) -> bool`
- `set_floating_always_on_top(always_on_top: bool) -> ()`
- `show_main_window() -> ()`
- `quit_app() -> ()`

### Events

- `timer:state` — Emitted on every state transition and active tick (`TimerSnapshot`).
- `app:data-updated` — Emitted when tray or backend updates settings/profiles (e.g., sound mute toggle from tray).
- `app:missed-interval` — Emitted when sleep/wake or restart recovery detects missed interval(s).
