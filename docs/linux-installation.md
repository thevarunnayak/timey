# Installing Timey on Linux

## System Requirements

- 64-bit (`x86_64`) Linux desktop distribution.
- GTK / WebKitGTK 4.1 runtime libraries (included in most modern desktop installations; AppImage bundles core dependencies).

## Installation Options

### Option A: Debian / Ubuntu (`.deb`)

1. Download `Timey-<version>-Linux-x64.deb` from GitHub Releases.
2. Install via `apt` so runtime dependencies resolve automatically:
   ```bash
   sudo apt install ./Timey-<version>-Linux-x64.deb
   ```
3. Launch **Timey** from your application menu or run `timey`.

### Option B: Fedora / RHEL / openSUSE (`.rpm`)

1. Download `Timey-<version>-Linux-x64.rpm`.
2. Install via `dnf`:
   ```bash
   sudo dnf install ./Timey-<version>-Linux-x64.rpm
   ```

### Option C: Universal Portable (`.AppImage`)

1. Download `Timey-<version>-Linux-x64.AppImage`.
2. Make it executable and run:
   ```bash
   chmod +x Timey-<version>-Linux-x64.AppImage
   ./Timey-<version>-Linux-x64.AppImage
   ```
   _(On Ubuntu 22.04+, `libfuse2` may be required to run AppImages: `sudo apt install libfuse2`.)_

## Desktop Environment Notes

- **GNOME System Tray**: GNOME hides legacy system trays by default; install the **AppIndicator and KStatusNotifierItem Support** extension (`gnome-shell-extension-appindicator`) to see the Timey tray menu.
- **Wayland Global Shortcuts & Floating Position**: Wayland security policies restrict global hotkey registration and programmatic window placement on some compositors. Standard in-app shortcuts and tray controls continue working normally.
- **User Data Location**: `~/.config/app.timey.desktop/` and `~/.local/share/app.timey.desktop/`.
