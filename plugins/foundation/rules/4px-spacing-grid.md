# 4px Spacing Grid Scale (Critical)

All layout spacing in both the website and the apps (`gap`, `padding`, `margin`, `padding-inline`, `padding-block`, `margin-inline`, `margin-block`, and section insets) **MUST** use strict **4px multiples** (`0`, `4px`, `8px`, `12px`, `16px`, `20px`, `24px`, `28px`, `32px`, `40px`, `48px`).

## Forbidden off-grid spacing
- Never use arbitrary off-4px values for layout spacing: `3px`, `5px`, `6px`, `7px`, `9px`, `10px`, `11px`, `13px`, `14px`, `15px`, `18px`, `22px`.
- Never mix `10px` and `12px` or `6px` and `8px` across sibling controls or sections.

## Allowed exceptions (exact only)
- `1px` for hairline borders, dividers, and `outline-offset`.
- `2px` ONLY for tight micro-gaps inside compact inline badges, segmented control tracks, or title/subtitle vertical stacking (`gap: 2px`).
- Concentric nested border radii (`outer = inner + padding`) and optical `-2px` icon-side button padding adjustments when documented.
- `env(safe-area-inset-*)` expressions (keep the fallback base on a 4px multiple, e.g., `max(12px, env(safe-area-inset-bottom, 0px))`).

## Grouping rhythm
- Gap between distinct groups must be at least `2×` the gap inside a group (e.g., `8px` within a group → `16px` or `24px` between groups; `12px` card padding/gap → `24px` section gap).

## Compose
The same numbers apply in `dp`: `Arrangement.spacedBy(8.dp)`, `padding(16.dp)`, never `10.dp` or `14.dp`. Use the spacing values in `apps/shared/designsystem` where one exists. `1.dp` is for hairlines and `2.dp` for the tight gaps listed above. Use `WindowInsets` where the web uses `env(safe-area-inset-*)`.
