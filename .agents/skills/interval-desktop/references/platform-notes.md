# Tauri 2 & OS Platform Notes

## Platform Differences & Limitations

### macOS

- **Menu Bar / Tray**: Tray icon sits in the top-right menu bar. Left-clicking opens the menu by default unless configured otherwise. Use template-friendly monochrome PNGs where appropriate.
- **Hide-to-Tray**: Closing the main window hides it; `ActivationPolicy::Regular` vs `Accessory` affects Dock icon visibility. Keeping `Regular` (or toggling carefully) ensures nontechnical users can always re-open from Dock or menu bar.
- **Notifications**: Requires notification permission (`tauri-plugin-notification`); unsigned dev binaries may require System Settings approval on macOS.
- **Signing & Notarization**: Public `.dmg` / `.app` distribution requires Developer ID Application signing (`codesign`) and Apple notarization (`notarytool`).

### Windows

- **Notification Area**: System tray icons may collapse into the overflow chevron (`^`) depending on Windows user preferences. Left-click / double-click restores the window; right-click opens the context menu.
- **Toast Notifications**: Uses Windows AppUserModelID / Toast APIs via `tauri-plugin-notification`.
- **Autostart**: Uses Registry Run key (`HKCU\Software\Microsoft\Windows\CurrentVersion\Run`) via `tauri-plugin-autostart`.

### Linux

- **System Tray**: Requires `libayatana-appindicator3` or `libappindicator3` (and StatusNotifierWatcher extension on GNOME, e.g., `gnome-shell-extension-appindicator`). On minimal window managers without a tray daemon, the tray menu may be unavailable—always keep the main window & floating window accessible.
- **Notifications**: Uses `libnotify` / D-Bus `org.freedesktop.Notifications`.
- **Global Shortcuts**: Works reliably under X11; Wayland compositors restrict global shortcut grabbing (`xdg-desktop-portal` GlobalShortcuts support varies by compositor). Document this clearly.
- **Audio (`rodio` / ALSA / PulseAudio / PipeWire)**: Requires `libasound2-dev` at build time on Debian/Ubuntu and ALSA/PipeWire runtime audio output.
