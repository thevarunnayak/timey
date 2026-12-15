# Timey

**Timey** is a lightweight, offline-first, privacy-first desktop productivity utility built with **Tauri 2 (Rust)** and **React + TypeScript + Tailwind CSS v4** — available now for **Windows**, with macOS and Linux coming soon.

Configure recurring focus intervals, movement breaks, hydration reminders, eye breaks, or stretching routines with native alarms, desktop notifications, a system tray menu, and an always-on-top floating mini timer.

## Download Timey for Windows

- **Version:** `v1.0.2`
- **Platform:** Windows 10/11, 64-bit (`x64`)

[**Download for Windows**](https://github.com/thevarunnayak/timey/releases/latest/download/Timey-1.0.2-Windows-x64-Setup.exe)

> **Note:** macOS and Linux builds are coming soon.
>
> Visit the [GitHub Releases](https://github.com/thevarunnayak/timey/releases) page for the `.msi` installer, SHA-256 checksums, and release notes.

---

## Key Capabilities

- **Authoritative Rust Timer Engine**: Monotonic `Instant` deadline scheduling—accurate countdowns without JavaScript `setInterval` drift.
- **Automatic Recurring Cycles**: Countdown -> Alarm (for configured duration) -> Automatic stop -> Next interval starts automatically until paused or stopped.
- **Native Audio Alarm Engine**: Local built-in sounds (`Gentle`, `Classic`, `Digital`, `Soft Bell`, `Silent`), volume control, preview, manual dismissal, and validated local custom audio import.
- **Background & System Tray Operation**: Close-to-tray, minimize-to-tray, dynamic tray controls, and clean shutdown.
- **Floating Mini Timer**: Separate compact, draggable, always-on-top window synchronized in real time with the shared Rust engine.
- **Profiles & Presets**: Quick presets (`15m`, `30m`, `45m`, `60m`) plus independent profiles (`Deep Work`, `Movement`, `Hydration`, `Eye Break`, `Stretching`, `Custom`).
- **Sleep/Wake Recovery**: Configurable wake policies (`notify_once` default, `skip_missed`, `restart_fresh`) without replaying missed alarm storms.
- **100% Local & Private**: Zero accounts, zero servers, zero telemetry, zero ads, zero internet requirement.

---

## Documentation

| Document                                                       | Description                                            |
| :------------------------------------------------------------- | :----------------------------------------------------- |
| [ARCHITECTURE.md](./ARCHITECTURE.md)                           | High-level system architecture and state machine       |
| [CONTRIBUTING.md](./CONTRIBUTING.md)                           | Engineering workflow, standards, and commit rules      |
| [docs/development.md](./docs/development.md)                   | Local development setup and scripts                    |
| [docs/architecture.md](./docs/architecture.md)                 | Detailed IPC contracts, Rust modules, and lifecycle    |
| [docs/design-system.md](./docs/design-system.md)               | Visual tokens, typography, themes, and accessibility   |
| [docs/testing.md](./docs/testing.md)                           | Test pyramid, suites, and quality gates                |
| [docs/desktop-integration.md](./docs/desktop-integration.md)   | Tray, notifications, audio, shortcuts, and OS notes    |
| [docs/packaging.md](./docs/packaging.md)                       | Native bundle generation for Windows, macOS, and Linux |
| [docs/releases.md](./docs/releases.md)                         | Release process, signing, notarization, and checksums  |
| [docs/security.md](./docs/security.md)                         | Tauri 2 capabilities, CSP, and safe file import rules  |
| [docs/windows-installation.md](./docs/windows-installation.md) | End-user Windows install guide                         |
| [docs/macos-installation.md](./docs/macos-installation.md)     | End-user macOS install guide (installers coming soon)  |
| [docs/linux-installation.md](./docs/linux-installation.md)     | End-user Linux install guide (installers coming soon)  |

---

## Quick Start (Developers)

Prerequisites: **Node.js >= 22**, **pnpm**, and **Rust (stable)**. See [docs/development.md](./docs/development.md) for OS build dependencies.

```bash
pnpm install
pnpm tauri dev
```

## License

MIT — see [LICENSE](./LICENSE).
