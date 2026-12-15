# Component & Accessibility Specs

## Primary Screens

1. **Timer (`MainTimerView`)**: Profile pill selector, large tabular countdown + subtle SVG progress ring/bar, status badge (`Idle` / `Running` / `Paused` / `Alarm` / `Stopped`), primary action cluster (Start/Pause/Resume, Restart, Skip, Stop/Reset), next-interval summary, and floating-window toggle.
2. **Profiles & Presets (`ProfilesView`)**: Quick duration presets (`15m`, `30m`, `45m`, `60m`) + editable profiles (`Deep Work`, `Movement`, `Hydration`, `Eye Break`, `Stretching`, `Custom`). Safe prompt/policy when switching profiles while a timer is active.
3. **Settings (`SettingsView`)**: Clean categorized sections (`General`, `Timer`, `Sound`, `Notifications`, `Appearance`, `Shortcuts`, `About`), validated inputs, audio preview button, local custom sound picker, and safe "Reset to defaults" confirmation.
4. **Floating Mini Timer (`FloatingTimerView`)**: Dedicated compact window (`?window=floating` or `/floating` route) with drag region (`data-tauri-drag-region`), live tabular countdown, status dot, Pause/Resume, Restart, Dismiss Alarm, size toggle (`compact` / `standard`), pin-on-top toggle, and close/hide button.
5. **Onboarding (`OnboardingFlow`)**: Concise 1-screen/step setup on first run (interval, sound, notifications, minimize-to-tray) with an immediate Skip option.

## Accessibility Checklist

- Minimum WCAG AA contrast (`>= 4.5:1` body text, `>= 3:1` UI icons/borders).
- Icon-only buttons (tray toggle, pin, dismiss, close) require explicit `aria-label` and `title`.
- Modal dialogs (alarm overlay if enabled, profile editor, reset confirmation) trap focus or dismiss on `Escape` cleanly without blocking OS interaction.
