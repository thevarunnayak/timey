# Releases, Signing & Notarization

## Versioning Policy

Timey follows **Semantic Versioning (`MAJOR.MINOR.PATCH`)**.
Before cutting a release tag `vX.Y.Z`, versions must match across:

- `package.json`
- `src-tauri/Cargo.toml`
- `src-tauri/tauri.conf.json`

## GitHub Actions Release Flow

Triggered on tag push (`v*.*.*`) or manual workflow dispatch:

1. Validate version parity against tag.
2. Run lint, formatting, type checking, frontend unit tests, and Rust tests.
3. Build native installers in parallel across `windows-latest`, `macos-latest` (`aarch64` + `x86_64`), and `ubuntu-22.04`.
4. Verify every expected artifact exists and is non-empty.
5. Generate `SHA256SUMS.txt` across all release assets.
6. Create a **draft** GitHub Release containing generated release notes and checksums. Public publishing requires explicit maintainer review and approval.

## Code Signing & Notarization

### macOS (Developer ID + Notarization)

Configure the following GitHub Actions secrets for signed/notarized public `.dmg` builds:

- `APPLE_CERTIFICATE` (base64 `.p12`)
- `APPLE_CERTIFICATE_PASSWORD`
- `APPLE_SIGNING_IDENTITY`
- `APPLE_ID`, `APPLE_PASSWORD` (app-specific), `APPLE_TEAM_ID` (or App Store Connect API Key secrets)

Unsigned local/development builds will trigger macOS Gatekeeper warnings unless signed and notarized; see [docs/macos-installation.md](./macos-installation.md).

### Windows (Authenticode)

Configure `WINDOWS_CERTIFICATE` (base64 `.pfx`) and `WINDOWS_CERTIFICATE_PASSWORD` (or Azure Trusted Signing) in CI secrets to avoid Windows SmartScreen unknown-publisher warnings.

## Optional Tauri Updater

Post-v1 updates may enable `tauri-plugin-updater` with Ed25519 signature verification (`TAURI_SIGNING_PRIVATE_KEY` in CI only). Timey operates completely offline without requiring an update server.
