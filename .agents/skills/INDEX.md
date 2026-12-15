# Interval Engineering Skill Index

This workspace defines five specialized project skills in `.agents/skills/` using Antigravity's standard workspace skill discovery convention (`.agents/skills/<skill-name>/SKILL.md`).

| Skill                  | Location                                                                        | When to Invoke                                                                                                                                                                                                                                      |
| :--------------------- | :------------------------------------------------------------------------------ | :-------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `interval-engineering` | [.agents/skills/interval-engineering/SKILL.md](./interval-engineering/SKILL.md) | **Always** before designing, refactoring, or implementing any frontend or Rust feature, defining data contracts, modifying state management, or reviewing code.                                                                                     |
| `interval-design`      | [.agents/skills/interval-design/SKILL.md](./interval-design/SKILL.md)           | **Always** before creating or modifying UI components, CSS tokens, themes, layouts, typography, icons, accessibility attributes, or the floating mini-timer view.                                                                                   |
| `interval-testing`     | [.agents/skills/interval-testing/SKILL.md](./interval-testing/SKILL.md)         | **Always** when writing unit, component, integration, or Rust tests, fixing bugs (regression workflow), or validating builds before marking any phase complete.                                                                                     |
| `interval-desktop`     | [.agents/skills/interval-desktop/SKILL.md](./interval-desktop/SKILL.md)         | **Always** when implementing or modifying Tauri commands/events, the Rust timer engine, audio alarm playback, system tray, native notifications, window management, persistence, global shortcuts, autostart, sleep/wake recovery, or capabilities. |
| `interval-release`     | [.agents/skills/interval-release/SKILL.md](./interval-release/SKILL.md)         | **Always** before any Git commit/branch operation, GitHub Actions workflow edit, bundle/installer generation, checksum/signing/notarization configuration, or release preparation.                                                                  |

## Discovery & Precedence

Antigravity automatically discovers `.agents/skills/*/SKILL.md` from the workspace root (`.git` root). `AGENTS.md` at the repository root provides always-on summary guardrails and directs agents to activate the relevant skill(s) before acting.
