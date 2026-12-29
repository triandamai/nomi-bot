---
name: attention-to-detail
description: Checks the 1 to 4 pixel details of an interface, such as borders that don't meet, dead gaps beside dividers, double borders, repeated titles and mismatched shared controls. Use alongside final-visual-gate before finishing any interface change.
---

# Attention to Detail

Interfaces feel careful or careless in the details people stop seeing once a layout roughly works: a border that ends `1px` short, a dead gap beside a divider, a title written twice.

## 1. Borders and seams
Lines that cross must meet exactly: no gap, no step, no overhang.

1. **No invisible moat.** Don't combine `border: 1px solid transparent` with an outer ring drawn by `box-shadow`. Children then stop `1px` short of the ring. Use a real border, or `border: 0` with the ring, plus a real border under `@media (forced-colors: active)`.
2. **Children don't paint over the container's border.** A `52px` header with a bottom border has `51px` inside. Use `box-sizing: border-box`, `grid-template-rows: minmax(0, 1fr)`, and `min-height: 0` on children that fill it.
3. **Dividers are `1px` wide in layout.** Widen the drag area with a pseudo-element, not with the divider's own width, which leaves an empty channel beside it.
4. **No orphan dividers.** When a pane collapses, its divider in the top bar and any two-tone background go too.
5. **Split lines run straight.** The seam in the top bar and the divider below it align within `0.5px`, at rest, while dragging and on hover.
6. **Nested corners.** Inner radius is outer radius minus the padding between them, or `0` when flush with a straight edge.

In Compose, the usual causes are a `border` drawn inside a clipped shape, a `Divider` placed beside a pane that also has a border, and fractional `dp` positions. Snap to whole pixels where lines meet.

## 2. Copy
1. **One title per view.** If the header says Settings, the panel below doesn't.
2. **No echoes.** Don't print the project name as a subtitle when the top bar already shows it.
3. **No filler.** Keep a sentence only if it gives a real limit, status, consequence or next step.
4. **No uppercase labels, nothing bolder than `500`.**

## 3. Shared parts
1. One control per action on a screen.
2. Navigation and headers come from one shared component and sit at the same coordinates on every screen.
3. Spacing follows the `4px` grid.

## 4. Look at double size
Full-page captures hide these defects. Capture crops at a device scale of 2, in Light and Dark, and open each one:

1. The top corners of the main frame, where header borders meet the outer edge.
2. Where the top bar meets a split divider. The line runs unbroken and the next pane starts right against it.
3. The same top bar with the pane collapsed. No leftover line, one title.
4. Navigation on two different screens, compared side by side.

Turn anything you fix into a test on geometry, for example `Math.abs(pane.left - divider.right) <= 0.5`.
