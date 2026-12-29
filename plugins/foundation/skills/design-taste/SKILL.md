---
name: design-taste
description: Layout judgment, surface cleanliness, plain copy and mobile gesture feel, learned from real visual reviews. Read before designing, restyling or reviewing any screen, drawer, sheet, dialog, card or marketing image.
---

# Design Taste

Read `DESIGN.md` for the exact values. This skill is the judgment behind them.

## 1. Surfaces
- **White with hairlines, not grey.** In Light mode, separate surfaces with a `1px` border on pure white. A grey backdrop makes everything on it look dull.
- **No stark blocks.** Message bubbles and highlighted cards use a soft neutral surface, a hairline border and normal text color, never solid black in Light or solid white in Dark.
- **Quiet selection.** Selected cards and chips use a soft accent fill and an accent border, not a dark outline or a grey fill.
- **Calm drawers.** When a side drawer pushes the screen aside, the screen stays full size and bright. No dark overlay, no shrinking, no shadow along the edge.

## 2. Subtract first
- If a screen feels crowded, remove copy, pills and decoration before making anything smaller.
- Never repeat an input across steps. If step 1 asked for it, step 2 doesn't.
- Never put the same control on a screen twice, such as search in both the header and the drawer.
- Prefer patterns people already know from their phone and computer. Don't invent an indicator when a standard one reads instantly.
- Consumer pages aren't dashboards. No walls of numbers, unexplained bars, stacked badges or internal terms.

## 3. The person's point of view
- Finish what the person came to do first, and say so calmly. Offer the next thing below it.
- Never write as if they already joined something they haven't.
- Titles must be honest. "Top 10" shows ten rows, with quiet empty ones if there are fewer.
- Use one word for each thing in the product, everywhere.

## 4. Alignment and size
- In a two-column dialog, the form lines up with the visual center of the picture beside it, and the main button stays anchored at the bottom across steps (`grid-template-rows: 1fr auto 1fr`).
- The same control has the same size, spacing and type on every screen.
- Pickers show whole options. Never cut a row of choices in half with an arbitrary height.
- Offset borderless inline links with a negative margin on their row, not on the first child, so wrapped lines stay aligned.
- At 100% zoom: no double borders, no control touching the edge of its card, no word or button sliced at a frame edge.

## 5. On a phone
- Drawers follow the finger from start to end, on every screen that has one.
- Pickers open as bottom sheets that swipe away, not as floating desktop menus.
- Lists use comfortable rows with a clear title and preview, not small pills.
- Composers stay uncluttered, with targets of at least `44px`.
- Dictated text must not repeat when interim results turn final.

## 6. On a desktop
- Rows with actions support right-click, and the menu stays inside the window.
- Creating or adding something never replaces what was there.

## 7. Marketing images and video
- Share images are `1200×630`: white, one short title, the logo, and one large real screenshot. No paragraph, no web address, no collage of devices.
- Videos show a poster and load only when played. Never download a whole file on page open.

## 8. Check it like a person
Run `final-visual-gate` before finishing. Click with a real pointer rather than calling `.focus()` or `.fill()`, because an invisible layer can block the pointer while tests still pass.
