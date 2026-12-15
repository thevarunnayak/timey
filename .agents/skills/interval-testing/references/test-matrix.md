# Test Matrix & Verification Commands

## Required Verification Commands

```bash
# Frontend formatting, lint, typecheck, unit/component tests, build
pnpm format:check
pnpm lint
pnpm typecheck
pnpm test
pnpm build

# Rust formatting, lint, unit/integration tests
cd src-tauri
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test

# E2E UI flow tests (Playwright with deterministic IPC mock)
pnpm test:e2e
```

## Critical Scenario Matrix

| Area                  | Must-Test Scenarios                                                                                                                                                                                                                                                          |
| :-------------------- | :--------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Timer State Machine   | Start from Idle/Stopped, Pause preserves remaining, Resume continues, Restart resets full duration & runs, Stop cancels timer & alarm, Skip dismisses alarm & starts next cycle, Reset returns to Idle, invalid transitions rejected, concurrent commands serialized safely. |
| Alarm Engine          | Built-in sound selection (`gentle`, `classic`, `digital`, `softBell`, `silent`), volume clamping `0..=100`, duration auto-stop, manual dismiss stops immediately, duplicate alarm guard, missing/corrupt custom file fallback.                                               |
| Persistence           | Save/load settings, profiles, window position, active session snapshot; corrupted JSON creates `.bak` and falls back to defaults without crash.                                                                                                                              |
| Sleep / Wake          | Monotonic elapsed vs persisted wall-clock wake delta triggers chosen policy (`notify_once`, `skip_missed`, `restart_fresh`) without replaying a storm of missed alarms.                                                                                                      |
| Profiles & Validation | Reject `0s` interval or `0s` alarm duration (unless silent/valid bounds); safe switching confirmation when timer is Running/Paused/Alarm.                                                                                                                                    |
| Tray & Windows        | Close-to-tray hides instead of exiting; explicit Quit stops alarms & exits cleanly; floating window syncs via shared engine events.                                                                                                                                          |
