---
name: interval-testing
description: >-
  Governs unit, component, integration, Rust, end-to-end, regression, and build validation
  testing for Interval. Invoke whenever writing tests, diagnosing or fixing bugs, or running
  verification gates across TypeScript and Rust.
---

# Interval Testing Skill

No feature is complete and no phase passes without verified automated tests and clean builds. Never report a test or build as passing unless you executed it after your latest edit and observed all assertions pass.

## Test Pyramid & Ownership

1. **Rust Unit & State-Machine Tests (`cargo test`)**:
   - Authoritative timer transitions (`Idle`, `Running`, `Paused`, `Alarm`, `Stopped`) and illegal-transition rejection.
   - Monotonic deadline math, zero-drift remaining/elapsed calculations, automatic repetition, restart, skip, reset.
   - Sleep/wake recovery policies (`notify_once`, `skip_missed`, `restart_fresh`) and duplicate-alarm prevention.
   - Persistence serialization, schema fallback, corrupted JSON recovery, and input validation (rejecting zero-length intervals).
   - Audio asset validation and alarm cancellation guarantees.
2. **Frontend Unit & Component Tests (`vitest` + `@testing-library/react`)**:
   - Duration formatting, validation schemas (Zod), store synchronization against mocked Tauri events.
   - UI interactions for Timer controls, Presets/Profiles CRUD + active-timer switch confirmation, Settings, Onboarding, and Floating Mini Timer.
   - Accessibility assertions (roles, `aria-label`, `aria-checked`, keyboard navigation).
3. **Integration & Build Verification**:
   - TypeScript check (`tsc --noEmit`), ESLint, Prettier check, Vite production build (`pnpm build`), Rust checks (`cargo check`, `cargo clippy -- -D warnings`, `cargo test`), and Tauri bundle verification (`cargo tauri build` on supported host OS).
4. **End-to-End Verification**:
   - Playwright browser tests against the Vite app with mocked Tauri IPC bridge to validate end-to-end user flows (onboarding -> timer -> profile switch -> settings -> floating route), and native Tauri bundle inspection on the host OS.

## Mandatory Bug-Fix Workflow

1. **Reproduce**: Confirm failure with a minimal test or reproduction command.
2. **Identify Root Cause**: Trace across frontend store, IPC boundary, and Rust engine.
3. **Add Regression Test**: Write a failing test capturing the exact bug before patching.
4. **Fix**: Implement minimal, clean fix.
5. **Validate**: Run affected suites plus full lint, typecheck, and build.
6. **Document**: Record any OS-specific caveat in `docs/testing.md`.

## Reference Guides

- [Test Matrix & Coverage Targets](./references/test-matrix.md)
