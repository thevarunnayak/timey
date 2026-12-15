---
name: interval-engineering
description: >-
  Governs software architecture, SOLID/DRY design, strict TypeScript and idiomatic Rust
  standards, state management, error handling, logging, security, performance, and code review
  for Interval. Invoke before designing, implementing, or refactoring any code or module.
---

# Interval Engineering Skill

Use this skill for every engineering change in Interval across both the React/TypeScript frontend (`src/`) and the Rust/Tauri backend (`src-tauri/`).

## Mandatory 10-Step Feature Workflow

1. **Understand Requirements**: Restate acceptance criteria, edge cases, and non-goals.
2. **Inspect Existing Implementation**: Read affected modules before proposing changes.
3. **Identify Affected Modules**: Map changes across frontend (`features/`, `services/`, `stores/`) and backend (`timer/`, `alarm/`, `commands/`, `persistence/`).
4. **Define Contracts**: Align Rust `serde` structs, Tauri commands/events, and TypeScript types (`src/types/`) before writing implementation logic.
5. **Design Architecture**: Keep presentation, application state, IPC adapters, and domain/engine logic strictly separated.
6. **Implement**: Write clean, small, single-purpose modules with zero duplicated business logic.
7. **Validate**: Run formatting, linting, type checking, and Rust `clippy`/`check`.
8. **Test**: Write and run unit, component, integration, and Rust tests (`interval-testing`).
9. **Document**: Update `ARCHITECTURE.md` or relevant `docs/*.md` when contracts or behavior change.
10. **Review**: Self-review diff against quality, security, and performance standards below.

## Architectural & Code Standards

- **Separation of Concerns**:
  - React components render UI and dispatch typed service actions; they never compute authoritative countdowns or mutate OS state directly.
  - `src/services/` wraps Tauri `invoke` / `listen` calls behind typed async interfaces so UI and tests can mock IPC cleanly.
  - `src-tauri/src/commands/` stays thin: validate/deserialize inputs, delegate to domain services (`timer/`, `alarm/`, `persistence/`, `windows/`), and return structured errors.
- **SOLID & DRY**: Extract shared helpers instead of duplicating state checks, duration formatting, or validation logic. Avoid premature abstractions—only introduce traits or generic layers when multiple concrete implementations or test seams require them.
- **Strict TypeScript**: `strict: true`, `noUncheckedIndexedAccess: true`, `noUnusedLocals: true`, `noUnusedParameters: true`. Never use `any` or blind type assertions (`as Foo`); parse external payloads with Zod or typed guards.
- **Idiomatic Rust**: Prefer explicit enums and `Result<T, AppError>` over `.unwrap()`/`.expect()` in runtime paths. Use `tokio` / `std::sync` primitives cleanly without holding mutex locks across `.await` points. Keep functions focused and avoid magic numbers—define named constants.
- **Error Handling & Logging**: Use a structured serializable error type in Rust (`thiserror` + `serde`) mapped to user-friendly messages in the UI. Log lifecycle transitions, persistence fallbacks, and audio/OS errors cleanly without logging sensitive user paths unnecessarily.
- **Size Discipline**: Split files exceeding ~250–300 lines into focused submodules. Avoid monolithic components or god stores.

## Reference Guides

- [Engineering Architecture & Contracts](./references/architecture-contracts.md)
- [Code Review Checklist](./references/code-review-checklist.md)
