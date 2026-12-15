# Installing Timey on macOS

## System Requirements

- macOS 12 (Monterey) or newer.
- Choose the installer matching your Mac:
  - **Apple Silicon (M1 / M2 / M3 / M4+)**: `Timey-<version>-macOS-arm64.dmg`
  - **Intel Mac**: `Timey-<version>-macOS-x64.dmg`

## Installation Steps

1. Download the `.dmg` file for your architecture from the [GitHub Releases](../../releases) page.
2. (Optional) Verify the SHA-256 checksum:
   ```bash
   shasum -a 256 Timey-<version>-macOS-arm64.dmg
   ```
3. Double-click the `.dmg` to open it, then drag **Timey.app** into your **Applications** folder.
4. Launch **Timey** from **Applications** or Spotlight.
5. Grant Notification permission when prompted so interval alerts can appear in Notification Center.

## Unsigned Development Builds (Gatekeeper Note)

Public releases signed with an Apple Developer ID and notarized by Apple open immediately.
If you are testing an **unsigned development build**, macOS Gatekeeper may block the first launch:

1. Control-click **Timey.app** in **Applications** and choose **Open**, or go to **System Settings > Privacy & Security** and click **Open Anyway**.
2. Alternatively (only for builds you compiled or explicitly trust):
   ```bash
   xattr -cr /Applications/Timey.app
   ```

## User Data Location

Settings and custom sounds are stored in `~/Library/Application Support/app.timey.desktop/`.
