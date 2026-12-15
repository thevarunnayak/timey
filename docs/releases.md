# Releases, Signing & Notarization

## Versioning Policy

Timey follows **Semantic Versioning (`MAJOR.MINOR.PATCH`)**.
Before cutting a release tag `vX.Y.Z`, versions must match across:

- `package.json`
- `src-tauri/Cargo.toml`
- `src-tauri/tauri.conf.json`

## GitHub Actions Release Flow

Triggered on tag push (`v*.*.*`) or manual workflow dispatch:

1. Validate version parity against tag and run quality gates (formatting, lint, type checking, frontend unit tests, Rust tests, and release-script gate tests) in `validate-version`.
2. Build native installers in parallel across `windows-latest`, `macos-latest` (`aarch64` + `x86_64`), and `ubuntu-22.04` (Windows and Linux builds do not require Apple credentials).
3. On macOS runners: validate Apple signing and notarization credentials at the beginning of each macOS build job, sign `Timey.app` (with Hardened Runtime and `src-tauri/Entitlements.plist`) and `.dmg`, notarize and staple both `.app` and `.dmg`, and verify `codesign`, `xcrun stapler validate`, and `spctl --assess` before uploading artifacts.
4. Verify every expected artifact exists and is non-empty across all platform builds before `publish-draft-release` proceeds.
5. Generate `SHA256SUMS.txt` across all release assets.
6. Create a **draft** GitHub Release containing generated release notes and checksums. Public publishing requires explicit maintainer review and approval.

## Code Signing & Notarization

### macOS Prerequisites

Building a signed and notarized public `.dmg` requires:

- Paid **Apple Developer Program** membership.
- A **Developer ID Application** certificate exported from Keychain Access as a `.p12` file.
- An **App Store Connect API Key** (`.p8`, recommended for CI) or an Apple ID **app-specific password** plus 10-character **Team ID**.

### macOS GitHub Actions Secrets

Configure these repository secrets (`Settings > Secrets and variables > Actions`) before running `.github/workflows/release.yml`:

- **Signing Certificate (Required)**:
  - `APPLE_CERTIFICATE`: Base64-encoded Developer ID Application `.p12` (`openssl base64 -A -in DeveloperID.p12`)
  - `APPLE_CERTIFICATE_PASSWORD`: Export password for `.p12`
  - `APPLE_SIGNING_IDENTITY` _(optional)_: `"Developer ID Application: <Name> (<TEAM_ID>)"`
- **Notarization — App Store Connect API Key (Recommended)**:
  - `APPLE_API_KEY`: Key ID
  - `APPLE_API_ISSUER`: Issuer UUID
  - `APPLE_API_KEY_P8`: Raw PEM or base64-encoded `.p8` private key
- **Notarization — Apple ID Fallback**:
  - `APPLE_ID`: Apple Developer email
  - `APPLE_PASSWORD`: App-specific password
  - `APPLE_TEAM_ID`: 10-character Apple Developer Team ID

**Missing-secret & local build behavior**:

- **Local development builds** (`pnpm tauri build` without signing env vars) remain unsigned/ad-hoc and succeed without Apple Developer credentials; see [docs/macos-installation.md](./macos-installation.md) for Gatekeeper notes on local unsigned builds.
- **Production release workflow** (`.github/workflows/release.yml`) **fails fast** if signing or notarization secrets are absent or incomplete and will not publish unsigned or unnotarized macOS artifacts.

### Windows (Authenticode)

Configure `WINDOWS_CERTIFICATE` (base64 `.pfx` or Azure Trusted Signing credentials) and `WINDOWS_CERTIFICATE_PASSWORD` in CI secrets to avoid Windows SmartScreen unknown-publisher warnings.

## Optional Tauri Updater

Post-v1 updates may enable `tauri-plugin-updater` with Ed25519 signature verification (`TAURI_SIGNING_PRIVATE_KEY` in CI only). Timey operates completely offline without requiring an update server.
