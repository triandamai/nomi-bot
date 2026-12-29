# Foundation Step 6: Optional Feature Generator Plan

**Goal:** `scripts/feature new orders --fields "…"` writes a feature that passes every test unedited, so work can start at the rules and the screens.

**Spec:** `docs/superpowers/specs/2026-12-26-app-foundation-design.md`, section 9.

## Decisions

- **Optional everywhere.** The guide by hand stays complete, and nothing checks how a feature was made.
- **Everything is decided before anything is written.** A wrong name, a taken folder or a missing table stops it with nothing changed.
- **The code is ordinary.** No header, marker or link to a template. It runs once per feature.
- **`--ui` gives a list with every state, not a form.** What people fill in, and how, is a design decision.
- **Choices are stored as numbers**, like in the messages. The migration says what each one means.
- **Optional values are emptied by naming them in `clear`**, since leaving a value out means it stays.
- **A reference must be in the same workspace.** One to a deleted record is allowed, so devices that were offline aren't refused.
- **Checks live in `foundation_core::checks` and `foundation_engine::checks`**, not in the generated code.

## Found on the way

- Text with a zero byte was answered with `internal`, which devices repeat forever. It is refused now.
- The website built a wrong address for features with two words.
- Changes of features without their own screen for problems were counted, but shown nowhere.
- Long names in the phone's menu wrapped.

## Tasks

1. Shared checks, and the fixes above, each with a test.
2. The script and its tests.
3. Three features made with it, with every type of field, a reference between two of them, and one without required text. Every test of the server, SDK, apps and website, unedited.
4. CI, guide and skill.
