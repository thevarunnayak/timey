---
name: interval-design
description: >-
  Governs UI/UX design, Tailwind CSS v4 tokens, typography, spacing, light/dark/system themes,
  accessibility, keyboard navigation, and component quality for Interval. Invoke before
  creating or modifying any UI component, layout, theme, or floating mini-timer view.
---

# Interval Design Skill

Interval is a calm, spacious, precision desktop utility inspired by the craft of Linear, Raycast, Things, and native Apple utilities—without copying any single app.

## Core Design Principles

- **Countdown Is the Centerpiece**: Generous breathing room around the active countdown (`tabular-nums`, crisp hierarchy). Secondary actions and metadata remain quiet until needed.
- **Restrained Palette & Zero Clutter**: Avoid generic SaaS dashboards, heavy drop shadows, neon gradients, or decorative noise. Use subtle 1px hairlines, soft surface elevation, and one restrained user-selectable accent color.
- **Complete Theme Parity**: Support `light`, `dark`, and `system` themes via CSS custom properties (`@theme` and semantic tokens in `src/styles/tokens.css`), switching instantaneously without flash.
- **Desktop Ergonomics**: Fixed-chrome utility layout with crisp window padding, responsive scaling for compact mode, and an ultra-clean floating mini-timer window (`always-on-top`, optional translucency, drag handle).

## Mandatory UI Standards

1. **Design Tokens Only**: Never hardcode hex/rgb colors or ad-hoc spacing inside components. Use semantic tokens (`--bg-canvas`, `--bg-surface`, `--bg-elevated`, `--border-subtle`, `--text-primary`, `--text-secondary`, `--accent`, `--status-running`, `--status-alarm`).
2. **Tabular Numerals**: Every timer readout, elapsed duration, and numeric input MUST apply `font-variant-numeric: tabular-nums` (`tabular-nums` utility) to eliminate horizontal jitter.
3. **All Interactive States**: Every interactive element MUST visibly style `default`, `hover`, `active`, `focus-visible`, and `disabled` states.
4. **Accessibility & Keyboard First**:
   - Semantic elements (`<button>`, `<nav>`, `<main>`, `<label>`, `role="tablist"`, `role="switch"` with `aria-checked`).
   - Full keyboard navigation, visible `:focus-visible` focus rings, `aria-live="polite"` for status transitions, and `prefers-reduced-motion` compliance.
5. **Iconography**: Use `lucide-react` exclusively with consistent stroke width (`1.75` or `2`) and accessible `aria-hidden="true"` when paired with labels (or `aria-label` for icon-only buttons).
6. **Visual Review**: After any meaningful UI edit, verify layout geometry, light & dark contrast, compact mode, and floating window rendering.

## Reference Guides

- [Design System Tokens & Palette](./references/design-tokens.md)
- [Component & Accessibility Specs](./references/component-specs.md)
