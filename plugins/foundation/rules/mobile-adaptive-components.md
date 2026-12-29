# Mobile-Adaptive Components (Critical)

Mobile is its own design, not a desktop card shrunk until it fits. Every shared component must feel made for a thumb on a `390px` phone and reflow cleanly down to `320px`. On the web, use container queries: `container-type: inline-size` and `@container (max-width: 440px)`.

## 1. Touch targets and type
- Desktop card buttons may be compact (`30px` tall).
- Inside `@container (max-width: 440px)`, every footer action is at least `44px` tall.
- Interactive rows (options, radio and checkbox rows, links in lists) are at least `44px` tall.
- Text inputs use `font-size: 16px` on touch devices so iOS Safari doesn't zoom. This is the one exception to the three text sizes.
- Readable text is never below `12px`.

## 2. Card content and footer
- Metadata, scopes and tags belong in the card body with the description, never in the footer beside the actions.
- Header text gets the full content width on mobile. Never squeeze a title between an avatar on the left and a status pill on the right. Either put the status on its own row above the title, or use a two-row grid: avatar and status on row 1, title and detail across the full width on row 2.
- Never leave a status pill alone at the bottom of a header, right above a border.

## 3. Footer actions
**Desktop (over `440px`):** group all buttons on the trailing edge with an `8px` gap, secondary before primary. Never split two buttons to opposite corners. The leading edge is only for information, such as a running total.

**Mobile (`440px` and under):** full-width rows, with DOM order the same as visual order.
- **1 button:** full width.
- **2 buttons:** equal halves (`grid-auto-flow: column; grid-auto-columns: minmax(0, 1fr); gap: 8px`). Never hardcode `1fr 1fr` where only one button might render.
- **3 or more:** secondary buttons side by side on the first row, the primary full width below them, under the thumb.
- Form submit buttons sit in a proper footer strip, never loose below the last input.

## 4. Compose
The same numbers apply in `dp`. Measure the component's own width with `BoxWithConstraints`, not the window's, because a card can be narrow on a wide desktop.
- Buttons, rows and icon buttons have a touch target of at least `44.dp`; Android guidance asks for `48.dp`, so use `48.dp` where there is room.
- Pad scrolling content and bottom bars with `WindowInsets.safeDrawing`, and keep composers above the keyboard with `imePadding()`.
- Text uses `sp` and must survive a font scale of 2.0 without clipping.

## 5. Before reporting done
- No horizontal overflow at `390px` or `320px`. Wide tables and code scroll inside their own container.
- Capture and look at every new or changed card at `390×844` in both Light and Dark.
