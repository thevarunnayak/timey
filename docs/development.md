# Development Guide

## Prerequisites

- **Node.js**: v22+ (tested on v25.x)
- **pnpm**: v9+ (`corepack enable` or npm global)
- **Rust**: stable toolchain (`rustc` + `cargo`)
- **Platform Native Dependencies (Tauri 2)**:
  - **macOS**: Xcode Command Line Tools (`xcode-select --install`)
  - **Windows**: Microsoft C++ Build Tools + WebView2 Runtime (built into Windows 10/11)
  - **Linux (Debian/Ubuntu)**:
    ```bash
    sudo apt-get update && sudo apt-get install -y \
      libwebkit2gtk-4.1-dev build-essential curl wget file \
      libxdo-dev libssl-dev libayatana-appindicator3-dev \
      librsvg2-dev libasound2-dev
    ```

## Common Commands

```bash
# Install frontend packages
pnpm install

# Run full desktop app in dev mode (Vite + Tauri Rust)
pnpm tauri dev

# Frontend-only checks
pnpm format:check
pnpm lint
pnpm typecheck
pnpm test
pnpm build

# Backend checks
cd src-tauri
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
```

## Project Layout

- `src/app/` — Root application shell, theme provider, onboarding gate
- `src/components/` — Reusable design-system primitives
- `src/features/` — `timer/`, `profiles/`, `settings/`, `floating-window/`, `alarm/`, `about/`, `onboarding/`
- `src/services/` — Typed Tauri IPC bridge and pure formatting/validation utilities
- `src/stores/` — Zustand UI mirrors synchronized with Rust events
- `src/types/` — Shared TypeScript contracts
- `src/styles/` — Tailwind CSS v4 entry and CSS token definitions
- `src-tauri/src/` — Rust engine (`timer/`, `alarm/`, `persistence/`, `tray/`, `notifications/`, `windows/`, `platform/`, `commands/`)
