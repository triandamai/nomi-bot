---
name: final-visual-gate
description: The last visual, overflow and interaction check for every interface change, across sizes and in Light and Dark. Must run before finishing any interface task, reporting it done or opening its pull request. Anything off is fixed and checked again.
---

# Final Visual Gate

Run this after every screen, component, dialog or styling change, before reporting done.

Never explain away a misalignment, a clipped row or a dead button as minor. Fix it, capture again, and look again until nothing is left.

## 1. What to capture

| Website | Light and Dark |
|---|---|
| Wide desktop | `1440×900` |
| Desktop | `1280×800` |
| Tablet | `820×1180`, then resized live to `768×1024` |
| Phone | `390×844`, and `320×568` for reflow |

| Apps | Light and Dark |
|---|---|
| Phone | One Android and one iOS size, plus font scale 2.0 |
| Tablet | One portrait size |
| Desktop | The default window, and the smallest it allows |

Include every dialog, menu, hover state and context menu you touched, and the Empty, Loading, Error and Populated states.

## 2. Measure it
On the website, check these in Playwright for each capture:

1. No sideways overflow: `document.documentElement.scrollWidth <= window.innerWidth`.
2. Dialogs fit inside the window. Rows in pickers and cards aren't sliced.
3. Visible inputs and buttons are at least `28px` tall on desktop, and main actions at least `44px` on phones. Controls side by side share a vertical center within `2px`.
4. Open menus stay inside the window and their pane, and nothing covers them. Check `document.elementFromPoint` near the top, middle and bottom of each.
5. Mobile rules don't leak onto desktop: card buttons stay compact, and headers don't wrap.
6. Only one navigation row is active at a time.
7. No console errors, page errors or failed requests in normal use.
8. Spacing follows the `4px` grid.

In the apps, assert the same things with Compose UI tests where they can be measured, and by eye where they can't.

## 3. Look at it
Open every capture. Numbers alone miss things.

- **Position:** columns share a center line, headers stay centered whatever sits beside them, no button floats with dead space around it.
- **Surfaces:** both themes checked, no harsh blocks or outlines, focus states clean, no raw colors.
- **Consistency:** the same control looks the same on every screen and comes from the shared design system.
- **Copy:** no repeated titles, no codes, no cut-off labels.
- **Interaction:** click every button, menu item and step yourself. No dead clicks.

## 4. Fix loop
Capture and measure, open every capture, fix the cause of each defect, run the type checks, lints and tests again, then capture the affected views again.

## 5. When you may stop
1. Every measurement passes.
2. Every capture you opened is free of defects in both themes.
3. Type checks, lints and tests pass on the final code.
4. The report lists what you saw running, what you fixed, and what is "unverified" because you didn't see it.
