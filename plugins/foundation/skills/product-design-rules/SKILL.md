---
name: product-design-rules
description: Decisions for designing or redesigning product screens, dashboards and AI workspaces, covering what to design first, icons, avatars, borders, navigation and composers. Use when starting a new screen or auditing an existing one.
---

# Product Design Rules

Based on the principles in smmd999/product-design-rules. Use with `design-taste`. Where they differ, `DESIGN.md` decides.

1. **Working screen first.** Design the main screen full of believable content, not an empty shell. Keep a redesign to the one or two moments that matter unless asked for more.
2. **Keep the brand on a redesign.** Fix the structure, remove labels nobody needs, and stay in the brand's own color family.
3. **No floating help text.** Put explanations in a tooltip or an expandable row, not loose between containers.
4. **Icons say what they do.** No sparkles or magic wands for AI. Use a plus for attachments. Choose filled or outlined icons once.
5. **No initials avatars.** Use real pictures or a deliberate geometric identity, not two letters in a circle.
6. **Hold back on lines and shadows.**
   - Small buttons, badges and avatars don't need borders. Aim for no more than 8 outlined containers on a screen.
   - Separate neighboring options with space, not vertical bars.
   - Composers are flat and at most `150px` tall at rest, with a send button whose corner follows the composer's.
   - Shadows stay soft: `12px` blur or less, low opacity. Gradients never fill space for its own sake.
7. **Navigation.**
   - Hovered and selected rows go darker than the sidebar in Light and lighter in Dark.
   - No counts on tabs and navigation unless someone needs them.
   - Controls side by side share one fill.
8. **Nothing placed by hand.** Everything sits in rows, columns and grids. Check each rendered edge and corner at full size before presenting.
