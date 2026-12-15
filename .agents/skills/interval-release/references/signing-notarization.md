# Signing & Notarization Reference

## macOS (GitHub Actions Secrets)

- `APPLE_CERTIFICATE`: Base64-encoded Developer ID Application `.p12`
- `APPLE_CERTIFICATE_PASSWORD`: Export password for `.p12`
- `APPLE_SIGNING_IDENTITY`: `"Developer ID Application: <Name> (<TEAM_ID>)"`
- `APPLE_ID` / `APPLE_PASSWORD` (app-specific password) / `APPLE_TEAM_ID` (or App Store Connect API Key `APPLE_API_KEY`, `APPLE_API_ISSUER`, `APPLE_API_KEY_PATH`) for `xcrun notarytool`.

## Windows (GitHub Actions Secrets)

- `WINDOWS_CERTIFICATE` (Base64 `.pfx` or Azure Trusted Signing credentials)
- `WINDOWS_CERTIFICATE_PASSWORD`
- Timestamp server: `http://timestamp.digicert.com`

## Tauri Updater (Optional Post-v1)

- `TAURI_SIGNING_PRIVATE_KEY` & `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`: Never stored in repo; only used in CI if updater signing is enabled.
