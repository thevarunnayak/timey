# Design System

Timey's visual system prioritizes **calm focus, spatial restraint, and native desktop clarity**.

## Color & Surface Hierarchy

All colors resolve through CSS custom properties in `src/styles/tokens.css`, switched via `data-theme="light" | "dark"` and `data-accent="slate" | "teal" | "amber" | "rose" | "mono"` on `:root`.

- **Canvas (`--bg-canvas`)**: `#FAFAFA` (light) / `#0D0E11` (dark)
- **Surface (`--bg-surface`)**: `#FFFFFF` (light) / `#14161B` (dark)
- **Elevated (`--bg-elevated`)**: `#F3F4F6` (light) / `#1C1F26` (dark)
- **Hairline Border (`--border-subtle`)**: `rgba(0,0,0,0.07)` (light) / `rgba(255,255,255,0.08)` (dark)
- **Text Primary (`--text-primary`)**: `#111318` (light) / `#F3F4F6` (dark)
- **Text Secondary (`--text-secondary`)**: `#5C6270` (light) / `#9CA3AF` (dark)

## Typography

- **UI Sans**: `-apple-system, BlinkMacSystemFont, "Inter", "Segoe UI", system-ui, sans-serif`
- **Countdown Display**: `clamp(3.25rem, 8vw, 4.5rem)`, weight `600`, tight tracking (`-0.03em`), `font-variant-numeric: tabular-nums`.
- **Floating Countdown**: `2.25rem` (`standard`) / `1.5rem` (`compact`), `tabular-nums`.

## Layout Architecture

- **Main Window**: Default `520 x 680` (min `420 x 560`), compact top navigation pill bar (`Timer`, `Profiles`, `Settings`, `About`), centered countdown stage, subtle status bar.
- **Floating Mini Timer**: Frameless, rounded card (`240 x 116` standard, `188 x 76` compact), draggable header/body, optional translucency, always-on-top pin toggle.

## Accessibility

- WCAG AA contrast across both light and dark themes.
- Keyboard shortcuts (`Space` start/pause inside timer view, `R` restart, `S` skip, plus configurable global shortcuts).
- `aria-live="polite"` status announcements and `prefers-reduced-motion` transition disabling.
