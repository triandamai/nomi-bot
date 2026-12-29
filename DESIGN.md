# Design

The one design standard for the website and the apps. Tokens start with `--ui-` on the web, and the same values are generated for Compose. The components themselves arrive with steps 4 and 5; this is what they are built to.

## 1. Foundations

**Structure.** Tokens, then primitives, then blocks, then shells, then screens. See [one design system](plugins/foundation/rules/one-design-system.md).

**Color**
- Surfaces are neutral: `--ui-bg`, `--ui-surface`, `--ui-surface-2`, separated by `--ui-border`.
- One accent, `--ui-accent`, for the primary action and live status. It is emerald until the product has its own brand color. The primary button is never plain black.
- Colors are defined in OKLCH in the token file, and nowhere else.
- Text contrast is at least 4.5:1, and 3:1 for large text and meaningful graphics. Color is never the only signal.

**Type**

| Token | Size | Used for |
|---|---|---|
| `--ui-text-lg` | `18px`, weight 500, line height 1.2 | View titles, main numbers |
| `--ui-text-md` | `14px`, 400 for body and 500 for titles and controls, line height 1.45 | Card titles, body, buttons, inputs |
| `--ui-text-sm` | `12px` | Details, times, badges, hints |

- One sans typeface. Monospace only for code. No weight above 500.
- Inputs use `16px` on touch devices so iOS doesn't zoom.
- Numbers that change or line up use tabular figures.
- Text inside a flexible row sets `min-width: 0`. Long addresses and ids may wrap anywhere.

**Space and shape**
- Everything follows the [4px grid](plugins/foundation/rules/4px-spacing-grid.md).
- Nested corners: outer radius is inner radius plus the gap between them.
- Images get a faint `1px` inset outline, and no gradient on top.

## 2. Words
- Write for the person using it, not the person who built it. No internal names, tool ids or exit codes.
- Drop filler: "Enter your email", not "Please enter your email address".
- Errors say what happened and what to do next. See [no raw error codes](plugins/foundation/rules/no-raw-error-codes.md).
- No small labels above titles, no subtitles that repeat the title, no middle dots, no arrows.
- Use believable example content in previews and tests, never lorem ipsum.

## 3. Phones
A phone screen is its own design. See [mobile-adaptive components](plugins/foundation/rules/mobile-adaptive-components.md).

- Touch targets are at least `44px`, and `48.dp` on Android where there is room.
- Hover styles sit inside `@media (hover: hover) and (pointer: fine)`. Press feedback is immediate: `scale(0.97)`.
- Controls don't select text or flash when tapped. Messages and data stay selectable.
- Never block zooming.
- App shells use `100dvh`, bottom bars add the safe area, and inner scroll areas set `overscroll-behavior: contain`.

## 4. Motion
First ask how often it happens:

| How often | Motion |
|---|---|
| All day, such as keyboard shortcuts and typing | None |
| Often, such as hover and tabs | Instant, or `120ms` on color and opacity |
| Sometimes, such as menus, dialogs and sheets | `180ms`, up to `400ms` for sheets |
| Rarely, such as a first welcome | Room for a little delight |

| Use | Curve |
|---|---|
| Enter, exit, state change | `cubic-bezier(0.22, 1, 0.36, 1)` |
| Moving on screen | `cubic-bezier(0.77, 0, 0.175, 1)` |
| Drawers and sheets | `cubic-bezier(0.32, 0.72, 0, 1)` |
| Hover and color | `ease` |
| Loops | `linear` |

- Animate `transform`, `opacity`, `clip-path` and small blurs. Progress bars scale, they don't change width.
- Never `transition: all`, never `ease-in`, never start from `scale(0)`. Start from about `scale(0.96)`.
- Menus grow from what opened them.
- Anything a person can tap or drag again can be interrupted halfway. Never ignore input while something animates.
- With reduced motion on, keep gentle fades and drop movement and loops.

## 5. Stability and access
- Nothing shifts when data, fonts or images arrive. Reserve the space.
- A copy button swaps its icon without changing width.
- Focus is always visible: a `2px` accent ring on `:focus-visible`.
- Forms check on submit, mark the field and explain it, and focus the first problem.
- Charts also offer a table.
- The target is WCAG 2.2 AA on the web, and labelled controls for TalkBack and VoiceOver in the apps.

## 6. Every screen
Empty, Loading, Error, Populated and Mobile, in Light and Dark.

## 7. Before it ships
- [ ] Type checks, lints and tests pass on the final code.
- [ ] No overflow at `320px`, and phone actions are at least `44px` tall.
- [ ] Captures looked at in every size and theme from the `final-visual-gate` skill.
- [ ] The report separates what was seen running from what is unverified.
