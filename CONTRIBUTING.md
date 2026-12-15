# Contributing to Timey

Thank you for contributing to **Timey**. Every change must uphold our engineering, design, desktop, testing, and release standards.

## Engineering Skills

Before working in any area, consult the project skills in [`.agents/skills/INDEX.md`](./.agents/skills/INDEX.md):

- [`interval-engineering`](./.agents/skills/interval-engineering/SKILL.md) — Architecture, TypeScript/Rust quality, contracts, error handling.
- [`interval-design`](./.agents/skills/interval-design/SKILL.md) — Design tokens, UI states, themes, accessibility.
- [`interval-testing`](./.agents/skills/interval-testing/SKILL.md) — Unit, component, Rust, integration, E2E, and regression workflow.
- [`interval-desktop`](./.agents/skills/interval-desktop/SKILL.md) — Tauri 2 APIs, Rust timer/alarm engines, tray, OS capabilities.
- [`interval-release`](./.agents/skills/interval-release/SKILL.md) — Git hygiene, CI/CD, packaging, signing, and release safety.

## Code Quality Standards

- **TypeScript**: Strict mode enabled (`strict: true`, `noUncheckedIndexedAccess: true`). Zero `any`. Validate inputs/forms with Zod + React Hook Form.
- **Formatting & Linting**: Prettier (`pnpm format:check`), ESLint (`pnpm lint`), Rust `cargo fmt --check`, and `cargo clippy --all-targets -- -D warnings`.
- **Modularity**: Keep UI components, Zustand mirrors, Tauri IPC adapters, and Rust domain modules small, cohesive, and single-purpose.
- **No Duplicated Logic**: Share time formatting, clamping, and validation helpers cleanly.

## Git & Pull Request Conventions

- **Branch Naming**: `feat/<short-name>`, `fix/<short-name>`, `docs/<short-name>`, `chore/<short-name>`.
- **Conventional Commits**:
  - `feat: add floating mini timer opacity slider`
  - `fix: stop alarm audio immediately on tray skip`
  - `docs: document Linux Wayland shortcut limitations`
- **Before Pushing / Opening a PR**:
  1. Run `pnpm format:check && pnpm lint && pnpm typecheck && pnpm test && pnpm build`.
  2. Run `cd src-tauri && cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test`.
  3. Inspect `git status` and `git diff` to ensure zero secrets, keys, or unintended artifacts are staged.
  4. Never force-push or rewrite shared branch history.
