# CI/CD & Artifact Matrix

## Target Runners & Bundles

| Platform                        | Runner                                         | Target Triple              | Expected Formats            |
| :------------------------------ | :--------------------------------------------- | :------------------------- | :-------------------------- |
| Windows x64                     | `windows-latest`                               | `x86_64-pc-windows-msvc`   | NSIS `.exe`, WiX `.msi`     |
| Windows ARM64 (optional matrix) | `windows-11-arm` (or supported ARM64 runner)   | `aarch64-pc-windows-msvc`  | NSIS `.exe`                 |
| macOS Apple Silicon             | `macos-latest`                                 | `aarch64-apple-darwin`     | `.dmg`, `.app.tar.gz`       |
| macOS Intel                     | `macos-15-intel` / `macos-latest` cross-target | `x86_64-apple-darwin`      | `.dmg`, `.app.tar.gz`       |
| Linux x64                       | `ubuntu-22.04`                                 | `x86_64-unknown-linux-gnu` | `.AppImage`, `.deb`, `.rpm` |

_(Note: Only claim an artifact/architecture as verified once built cleanly on its runner; if a runner is unavailable in the environment, mark it clearly in release notes.)_

## Canonical Release Asset Naming

Copy/rename built Tauri bundle outputs into consistent release names in CI and verify existence with `test -s`:

- `Timey-${VERSION}-Windows-x64-Setup.exe`
- `Timey-${VERSION}-Windows-x64.msi`
- `Timey-${VERSION}-macOS-arm64.dmg`
- `Timey-${VERSION}-macOS-x64.dmg`
- `Timey-${VERSION}-Linux-x64.AppImage`
- `Timey-${VERSION}-Linux-x64.deb`
- `Timey-${VERSION}-Linux-x64.rpm`
- `SHA256SUMS.txt`
