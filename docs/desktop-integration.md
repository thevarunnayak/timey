# Desktop Integration

## System Tray

- Powered by Tauri 2 `TrayIconBuilder` and `MenuBuilder` (`src-tauri/src/tray/`).
- Menu items dynamically update labels and enabled states:
  - `Show Timey`
  - `Start` / `Pause` / `Resume`
  - `Restart`
  - `Skip`
  - `Stop`
  - `Dismiss Alarm` (when in `Alarm` state)
  - `Sound: On / Off`
  - `Floating Timer: Show / Hide`
  - `Quit Timey`
- Only one tray icon (`with_id("main-tray")`) is created.

## Native Notifications

- Powered by `tauri-plugin-notification`.
- Dispatched for: interval completion / alarm start, missed interval upon sleep/wake, and optional session restoration notice.
- Permission failures are caught gracefully; audio and visual alarm states continue working independently of OS notification permissions.

## Audio Alarm Engine

- Powered by `rodio` using locally generated/packaged PCM WAV tones (`Gentle`, `Classic`, `Digital`, `Soft Bell`) plus `Silent`.
- No remote audio URLs.
- Custom local files (`.wav`, `.mp3`, `.ogg`, `.flac`) are validated for size and decodability before import and safely copied into `app_data_dir()/sounds/`.
- Playback automatically stops after `alarmDurationSecs` or immediately upon `dismiss_alarm()`, `stop()`, `skip()`, or `quit_app()`.

## Global Shortcuts & Autostart

- `tauri-plugin-global-shortcut`: configurable shortcuts for `Start / Pause`, `Restart`, `Skip`, and `Show / Hide`.
- `tauri-plugin-autostart`: configurable Launch at Login (`LaunchAgent` on macOS, Registry `Run` on Windows, XDG `.desktop` autostart on Linux).

## OS-Specific Limitations

- **Linux Wayland**: Global keyboard shortcuts and programmatic window positioning (`set_position`) are restricted by Wayland compositors; tray icons on GNOME require `AppIndicator` extension support.
- **OS Sleep & Force Termination**: Timey does not claim to wake the OS from sleep or run after `SIGKILL`/Task Manager termination. Upon wake or relaunch, the configured recovery policy reconciles elapsed time cleanly.
