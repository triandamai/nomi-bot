# Design Taste (Always Apply)

Before designing, restyling or reviewing any screen, sheet, dialog or card, read `DESIGN.md` and the `design-taste` skill.

## Less
- Delete text that doesn't help: filler subtitles, small uppercase labels above titles, section labels that repeat a tab.
- One title per view. One control per action. Never ask for the same thing twice in a flow.
- No middle dots or arrow symbols in copy or buttons. Separate metadata with space.

## Type and color
- One sans typeface. Monospace only for code. No serif in the product.
- Three text sizes: `12px`, `14px`, `18px`. Two weights: `400` and `500`. Nothing bolder.
- Neutral surfaces, with one accent for the primary action and live status.
- Tokens are named for what they do, and components never use raw color values.
- One icon set.

## Surfaces and motion
- Pure white in Light mode with hairline borders. No muddy grey behind content, no stark black or white blocks.
- Nothing moves when data, fonts or images arrive. Numbers that change use tabular figures.
- On phones: drawers and sheets follow the finger, and every touch target is at least `44px`.

## Every state
Design Empty, Loading, Error, Populated and Mobile for every screen, in Light and Dark.
