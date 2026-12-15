# Design System Tokens & Palette

## Semantic Token Contract (`src/styles/tokens.css`)

### Surfaces

- `--bg-canvas`: Primary window background (`#FAFAFA` light / `#0D0E11` dark)
- `--bg-surface`: Cards, sidebar/nav rail, and secondary containers (`#FFFFFF` light / `#14161B` dark)
- `--bg-elevated`: Popovers, active pills, floating controls (`#F3F4F6` light / `#1C1F26` dark)
- `--bg-subtle`: Hover fills and pressed wells (`rgba(0,0,0,0.04)` light / `rgba(255,255,255,0.05)` dark)

### Borders & Hairlines

- `--border-subtle`: 1px structural dividers (`rgba(0,0,0,0.07)` light / `rgba(255,255,255,0.08)` dark)
- `--border-strong`: Interactive control borders (`rgba(0,0,0,0.14)` light / `rgba(255,255,255,0.16)` dark)

### Typography

- `--text-primary`: Main countdown and headings (`#111318` light / `#F3F4F6` dark)
- `--text-secondary`: Labels, profile names, secondary metadata (`#5C6270` light / `#9CA3AF` dark)
- `--text-muted`: Helper captions and disabled copy (`#8B919E` light / `#6B7280` dark)
- Font stack: System UI sans (`-apple-system, BlinkMacSystemFont, "Inter", "Segoe UI", sans-serif`) and monospace/tabular numerals for countdown display.

### Restrained Accent Presets

Users can select an accent in Settings -> Appearance:

- `slate` (default calm neutral-indigo `#4F46E5` / `#818CF8`)
- `teal` (`#0D9488` / `#2DD4BF`)
- `amber` (`#D97706` / `#FBBF24`)
- `rose` (`#E11D48` / `#FB7185`)
- `mono` (`#18181B` / `#E4E4E7`)

### Motion & Radii

- `--radius-sm: 6px`, `--radius-md: 10px`, `--radius-lg: 14px`, `--radius-pill: 9999px`
- Transitions: `150ms cubic-bezier(0.2, 0.8, 0.2, 1)` (disabled under `prefers-reduced-motion: reduce`).
