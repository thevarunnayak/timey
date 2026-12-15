# Installing Timey on Windows

## System Requirements

- Windows 10 (version 1809 or newer) or Windows 11 (64-bit x64).
- Microsoft Edge WebView2 Runtime (preinstalled on Windows 11 and modern Windows 10; automatically bootstrapped by the installer if missing).

## Installation Steps

### Option A: NSIS Setup Installer (Recommended)

1. Download `Timey-<version>-Windows-x64-Setup.exe` from the [GitHub Releases](../../releases) page.
2. (Optional) Verify the SHA-256 checksum against `SHA256SUMS.txt`:
   ```powershell
   Get-FileHash .\Timey-<version>-Windows-x64-Setup.exe -Algorithm SHA256
   ```
3. Double-click the `.exe` installer and follow the setup wizard.
4. Launch **Timey** from the Start Menu (or optional Desktop shortcut).

### Option B: MSI Installer

1. Download `Timey-<version>-Windows-x64.msi`.
2. Double-click to install (or deploy silently via `msiexec /i Timey-<version>-Windows-x64.msi /quiet`).

## Uninstalling & User Data

- Uninstall via **Settings > Apps > Installed apps > Timey**.
- Settings and profiles are stored in `%APPDATA%\app.timey.desktop\` and `%LOCALAPPDATA%\app.timey.desktop\`.

## SmartScreen Note (Unsigned Pre-Release Builds)

If installing an unsigned development or pre-signing build, Windows Defender SmartScreen may display _"Windows protected your PC"_. Click **More info** -> **Run anyway** only if you downloaded the installer directly from the official release and verified its checksum.
