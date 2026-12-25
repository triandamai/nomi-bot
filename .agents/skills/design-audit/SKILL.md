---
name: design-audit
description: Audits NomiBot GPUI desktop and CMP mobile screens, components, and flows across UI polish, color/contrast, design system structure, layout/scroll integrity, states, and copy.
---

# NomiBot Design Audit

Use this skill to audit any screen, component, pull request, or the full NomiBot interface before shipping. It orchestrates the specialist skills in `.agents/skills/` into one ranked, evidence-based report.

## Orchestrated Skills

Read the matching skill when diving into a domain:
- `better-interface`: cross-discipline review orchestration and ranking
- `better-ui`: concentric radii, surface elevation, optical alignment, icons
- `better-colors`: OKLCH ramp discipline, semantic roles, measured contrast pairs
- `better-design-system`: layer boundaries, closed props, naming, tokens, component reuse
- `better-layout`: grouping, spacing, alignment, scroll containers, resize behavior
- `better-typography`: type scale, truncation, line height, wrapping, tabular numerals
- `better-accessibility`: keyboard navigation, focus states, hit targets, contrast floors
- `better-motion`: purposeful transitions and scroll/frame performance
- `better-writing`: plain human labels, errors, empty states, next actions
- `state-machine`: exhaustive single-component state enumeration

## NomiBot Audit Checklist

### 1. Token & Color Discipline
- All colors in `rust/crates/nomibot-desktop/src/ds/` and `src/views/` come from `NomiTokens` (`src/ds/tokens.rs`) — no raw hex scattered inside views or blocks.
- Both **Dark** and **Light** modes are checked and remain crisp with distinct background, rail, surface, border, and text steps.
- Contrast ratios are measured, never guessed.

### 2. Layout & Scroll Integrity (GPUI `0.2.2` / `gpui-component 0.5.1`)
- Scrollable non-virtualized regions use `nv_scroll_y` or `nv_scroll_y_stretch` (`src/ds/shells/scroll_area.rs`), never bare `overflow_y_scrollbar()` on tall flex columns that compress children.
- Long or dynamic threads (chat, showcase session) paginate and virtualize using `gpui::list(ListState)` with a vertical scrollbar.
- Every card and turn container carries `.flex_shrink_0()` and explicit `.w_full()` so children never overlap vertically or collapse horizontally.
- `nv_top_bar` leading titles keep `.flex_1().min_w_0()` so titles never collapse between mascot clusters and trailing controls.
- Single right-side drawer rule: Console and Inspector are mutually exclusive and hidden by default.

### 3. Mascot & Surface Craft
- Crew avatars use `nv_mascot` / `nv_agent_shape` / `nv_mascot_cluster` backed by `cached_polar_points()` with viewport culling (`bounds.intersects(&window.content_mask().bounds)`) and adaptive vertex stride.
- Nested surfaces keep concentric border radii where padding is even and subtle hairline borders (`t.border` / `t.border_strong`).
- Preview frames (`nv_artifact_preview_card`, `nv_image_preview_card`) use crisp solid bordered stages rather than washed-out translucent gradients.

### 4. State Coverage
- Every user-facing screen and block handles its relevant states: **Empty, Loading, Error, Populated, Streaming, Offline, Paginated**.
- Interactive flows (welcome, approvals, plans, selections, command palette, console drawer) have clean keyboard and focus transitions.

### 5. Plain Human Copy
- Refer to AI teammates as **Crew** (never generic "Agent" in user-facing copy where Crew fits).
- Never leak raw Rust `{:?}` enum names, internal error codes, HTTP status codes, or stack traces into UI text.

### 6. Verification Commands
- Run `cd rust && cargo test -p nomibot-desktop && cargo clippy -p nomibot-desktop --all-targets -- -D warnings`.
- Report honestly what was verified at runtime vs. visually inspected; mark unseen pixels as unverified.

## Output Format

Group findings by severity with exact `file:line` references:
1. **Critical** — broken interaction, overlap/clipping, crash, unreadable contrast, raw error leak
2. **High** — layout collapse on resize, missing core state, scroll lag / unvirtualized list, token bypass
3. **Medium** — inconsistent component reuse, cramped spacing, weak hierarchy, unclear copy
4. **Polish** — optical alignment, radius math, icon weight/consistency
5. **Summary & Verification** — checks run, pass/fail counts, what remains unverified
