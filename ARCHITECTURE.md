# Timey Architecture Overview

Timey uses a **backend-authoritative desktop architecture** powered by **Tauri 2 (Rust)** and **React + TypeScript**.

## System Topology

```text
+-------------------------------------------------------------------+
|                       React + TypeScript UI                       |
|   Main Window ("main")               Floating Window ("floating") |
|   - Zustand State Mirrors            - Zustand State Mirror       |
|   - Typed Tauri IPC Client           - Shared IPC Event Listener  |
+------------------------------+-------------------+----------------+
                               | Commands & Events |
                               v                   v
+-------------------------------------------------------------------+
|                     Tauri 2 Core / IPC Layer                      |
|   Commands (`src-tauri/src/commands/`)                            |
|   Events (`timer:state`, `alarm:event`, `settings:updated`)       |
+---------+----------------+----------------+----------------+------+
          |                |                |                |
          v                v                v                v
+---------------+  +---------------+  +------------+  +-------------+
| Timer Engine  |  | Alarm Engine  |  | OS Shell   |  | Persistence |
| (Monotonic +  |  | (rodio local |  | Tray, Win, |  | Atomic JSON |
| State Machine)|  | & custom WAV) |  | Notif, Key |  | AppData Dir |
+---------------+  +---------------+  +------------+  +-------------+
```

## Authoritative State Machine

```text
   [Idle] ---start()---> [Running] ---deadline---> [Alarm]
     ^                     |   ^                    |   |
     |                   pause | resume       alarm |   | skip() /
     |                     v   |             timeout|   | dismiss()
     |                   [Paused]                   |   |
     |                     |                        v   |
     +----reset()----------+---stop()----------> [Stopped]
                           ^                        |
                           +------restart()---------+--> [Running]
```

- **Idle**: Initial/reset state showing full configured interval remaining.
- **Running**: Monotonic deadline active; emits UI snapshots on transitions and throttled tick cadence.
- **Paused**: Preserves exact remaining milliseconds; cancels pending deadline task.
- **Alarm**: Audio playback active for configured `alarmDurationSecs` (unless `Silent`); auto-transitions to next `Running` cycle if `repeat` is enabled, or `Stopped` if repeat is disabled.
- **Stopped**: Timer stopped and any active alarm cancelled cleanly.

For detailed contracts, persistence schemas, and sleep/wake math, see [docs/architecture.md](./docs/architecture.md).
