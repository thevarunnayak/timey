# Packaging & Bundle Configuration

Timey uses the **Tauri 2 Bundler** configured in `src-tauri/tauri.conf.json` to build standalone native installers with zero runtime dependencies for end users.

## Supported Release Matrix

| Platform            | Target                     | Formats                       | Build Runner                                         |
| :------------------ | :------------------------- | :---------------------------- | :--------------------------------------------------- |
| Windows x64         | `x86_64-pc-windows-msvc`   | NSIS Setup `.exe`, WiX `.msi` | `windows-latest`                                     |
| macOS Apple Silicon | `aarch64-apple-darwin`     | `.dmg`, `.app`                | `macos-latest`                                       |
| macOS Intel         | `x86_64-apple-darwin`      | `.dmg`, `.app`                | `macos-latest` (cross-compile `x86_64-apple-darwin`) |
| Linux x64           | `x86_64-unknown-linux-gnu` | `.AppImage`, `.deb`, `.rpm`   | `ubuntu-22.04`                                       |

_(Optional secondary architectures such as Windows ARM64 and Linux ARM64 are only enabled/advertised when built and verified on native or cross-configured CI runners.)_

## Windows Bundle Settings

- NSIS installer (`installMode: "currentUser"`, Start Menu shortcut, optional Desktop shortcut, clean uninstaller, WebView2 `embedBootstrapper` or `downloadBootstrapper`).
- WiX MSI installer for enterprise/managed deployment.

## macOS Bundle Settings

- Bundle identifier: `app.timey.desktop`
- Minimum macOS version: `12.0`
- Category: `public.app-category.productivity`
- Drag-to-Applications `.dmg` layout + `.app` bundle.

## Linux Bundle Settings

- Desktop entry (`Timey.desktop`) with `Categories=Utility;Productivity;`
- Multi-resolution PNG icons (`32x32`, `128x128`, `256x256`, `512x512`).
- AppImage, Debian `.deb`, and RPM `.rpm` outputs.
