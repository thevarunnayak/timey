# Signing & Notarization Reference

## macOS Prerequisites (Apple Developer Account)

- Paid **Apple Developer Program** membership.
- A **Developer ID Application** certificate created in Apple Developer Portal and exported from Keychain Access as a password-protected `.p12` bundle (never `Apple Development` or `Mac App Distribution` for direct `.dmg` releases).
- Either:
  - An **App Store Connect API Key** (`.p8`, **recommended for CI** — avoids 2FA / app-specific password expiration), or
  - An Apple ID with an **app-specific password** and 10-character **Team ID**.

## macOS (GitHub Actions Secrets)

- **Signing Certificate (Required for production releases)**:
  - `APPLE_CERTIFICATE`: Base64-encoded Developer ID Application `.p12` (`openssl base64 -A -in DeveloperID.p12`)
  - `APPLE_CERTIFICATE_PASSWORD`: Export password for `.p12`
  - `APPLE_SIGNING_IDENTITY` _(optional)_: `"Developer ID Application: <Name> (<TEAM_ID>)"` (explicitly pin if the `.p12` / keychain contains multiple identities)
- **Notarization — Option A: App Store Connect API Key (Recommended)**:
  - `APPLE_API_KEY`: Key ID (e.g. `2X9R4HXF34`)
  - `APPLE_API_ISSUER`: Issuer UUID
  - `APPLE_API_KEY_P8`: Raw PEM contents or base64-encoded contents of `AuthKey_<KEY_ID>.p8` (written at runtime to `$RUNNER_TEMP` as `APPLE_API_KEY_PATH`)
- **Notarization — Option B: Apple ID Fallback**:
  - `APPLE_ID`: Apple Developer account email
  - `APPLE_PASSWORD`: App-specific password from `appleid.apple.com`
  - `APPLE_TEAM_ID`: 10-character Apple Developer Team ID

## macOS Bundle Hardening & Release Gates

- `src-tauri/tauri.conf.json` enables `bundle.macOS.hardenedRuntime: true` and `bundle.macOS.entitlements: "Entitlements.plist"`, leaving `signingIdentity` unset so local unsigned/ad-hoc builds still work without developer certificates.
- `src-tauri/Entitlements.plist` defines a minimal empty `<dict/>` (no unnecessary Hardened Runtime relaxations).
- `.github/workflows/release.yml` fails fast if signing or notarization secrets are missing/incomplete, notarizes & staples the `.dmg` if needed, and runs `.github/scripts/verify-macos-release.sh` (`codesign --verify --deep --strict`, `Developer ID Application` + `runtime` flags check, `Contents/_CodeSignature/CodeResources` check, `xcrun stapler validate`, and `spctl --assess`) on both the `.dmg` and the mounted `Timey.app` before uploading artifacts.

## Windows (GitHub Actions Secrets)

- `WINDOWS_CERTIFICATE` (Base64 `.pfx` or Azure Trusted Signing credentials)
- `WINDOWS_CERTIFICATE_PASSWORD`
- Timestamp server: `http://timestamp.digicert.com`

## Tauri Updater (Optional Post-v1)

- `TAURI_SIGNING_PRIVATE_KEY` & `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`: Never stored in repo; only used in CI if updater signing is enabled.
