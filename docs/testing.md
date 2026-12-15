# Testing Strategy

## Automated Test Suites

| Layer                           | Runner                                        | Scope                                                                                                                                                                                                   |
| :------------------------------ | :-------------------------------------------- | :------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| Rust Unit & Engine Tests        | `cargo test`                                  | State machine transitions, monotonic countdown math, repeat cycles, pause/resume/restart/skip/reset, sleep/wake policies, JSON persistence & corruption recovery, audio validation, alarm cancellation. |
| Frontend Unit & Component Tests | `pnpm test` (`vitest`)                        | Time formatting, Zod duration/profile validation, Zustand store sync, MainTimer, Profiles, Settings, Onboarding, FloatingTimer, accessibility roles.                                                    |
| Static Analysis                 | `pnpm lint && pnpm typecheck && cargo clippy` | Strict TypeScript, ESLint, Prettier, Rust Clippy (`-D warnings`).                                                                                                                                       |
| End-to-End Flow Tests           | `pnpm test:e2e` (`playwright`)                | Complete interactive browser-harness flows (onboarding -> timer -> profile switch -> settings -> floating window route) using deterministic IPC mock.                                                   |
| Native Bundle Verification      | `pnpm tauri build`                            | Validates actual `.app`/`.dmg` on macOS (or native runner bundles in CI).                                                                                                                               |

## Verification Policy

- Tests are never mocked at the cost of hiding real Rust state-machine logic; Rust tests exercise the real `TimerEngine`, `Persistence`, and `Alarm` modules directly.
- Playwright E2E validates real Vite-bundled DOM rendering and frontend IPC orchestration, while Tauri native packaging is verified directly via `tauri build` on each OS runner.
- Any platform/architecture not executed in the current environment is explicitly reported as unverified locally until built by CI.
