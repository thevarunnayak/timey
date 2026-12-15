---
description: Project-wide engineering, desktop architecture, UI design, testing, and release guardrails for Timey.
---

# Timey Workspace Rules

Timey is a cross-platform desktop productivity utility built with **Tauri 2 (Rust)** and **React + TypeScript + Vite + Tailwind CSS v4**.

## Mandatory Skill Activation

Before starting work in any domain below, read and follow the corresponding skill in `.agents/skills/` (see `.agents/skills/INDEX.md`):

1. **Architecture & Code**: `.agents/skills/interval-engineering/SKILL.md`
2. **UI / UX & Styling**: `.agents/skills/interval-design/SKILL.md`
3. **Testing & Bug Fixes**: `.agents/skills/interval-testing/SKILL.md`
4. **Tauri 2, Rust & OS Integrations**: `.agents/skills/interval-desktop/SKILL.md`
5. **Git, CI/CD & Packaging**: `.agents/skills/interval-release/SKILL.md`

## Core Non-Negotiables

- **Authoritative Backend Timer**: All timer timing, state transitions, alarm scheduling, persistence, and sleep/wake recovery live in Rust (`src-tauri`). Never use JS `setInterval` as the timer source of truth.
- **No Deprecated Tauri v1 APIs**: Use Tauri 2 APIs (`tauri::tray`, `tauri::menu`, `@tauri-apps/api/core`, capability JSON files in `src-tauri/capabilities/`).
- **Strict Type Safety & Security**: Strict TypeScript (`noImplicitAny`, `strict: true`), Zod validation for untrusted/imported input, least-privilege Tauri capabilities, safe Rust (no `unsafe` unless strictly justified and isolated), zero secrets committed.
- **Honest Verification**: Never report tests, builds, or installers as passing unless executed and verified in this environment.
- **Git & Release Safety**: Never force-push, rewrite shared history, push without explicit user authorization, or publish releases without explicit approval.
