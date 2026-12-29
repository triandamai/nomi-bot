# One Design System per Platform (Critical)

Interface code is built only from the shared design system of its platform:

| Platform | Source |
|---|---|
| Website | `web/src/lib/ui` |
| Android, iOS, desktop | `apps/shared/designsystem` |
| DevTools, a library that is independent of the app | `apps/devtools/src/commonMain/kotlin/app/devtools/ui` |

## Rules
1. **Look before you write.** Search the design system for something that already does the job.
2. **Rule of two.** A component used once lives beside its screen. Move it into the design system when a second screen needs it.
3. **One-way layers.** Tokens, then primitives, then blocks, then shells, then screens. A layer never imports from one after it.
4. **Presentational only.** Shared components take data and callbacks. They don't fetch, read global state or navigate.
5. **Closed options.** Appearance is chosen from a fixed list (`variant="primary"`), not from boolean flags or restyling from outside. Passing `class` or `Modifier` is for placement only.
6. **Tokens only.** No raw color values, and no `transition: all`.
7. **Same meaning on both platforms.** Token names and values match between web and apps. Change both in the same pull request.

Don't add a second component library beside these. If one is needed for a single control, wrap it once inside the design system.
