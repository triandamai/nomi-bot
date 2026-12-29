# Foundation Step 4: Apps Plan

**Goal:** One app for Android, iOS and desktop, in Compose Multiplatform, that works offline and shows changes from other devices as they happen.

**Spec:** `docs/superpowers/specs/2026-12-26-app-foundation-design.md`, section 7.

## Decisions

- **No Material library.** The design system is a small set of `Ui…` components, so it can match the website exactly.
- **One source for colors and sizes:** the website's `tokens.css`. `scripts/tokens.mjs` writes the Kotlin, and a test fails if they differ.
- **Models read again on every change.** There is no second copy of the data in the app; the SDK holds it.
- **Signing out rebuilds everything,** so nothing of one person can stay on screen for the next.
- **Pictures are part of the tests.** Each screen is drawn at four widths and two themes. Text that doesn't fit fails the test. Whether it looks good is for a person to judge.
- **A release refuses to build without an https server.**
- **A broker at `localhost` is taken to be where the server is,** so an emulator needs no extra setup. The SDK retries a lost connection at least every 15 seconds.

## Tasks

1. Tokens, design system, driver, and a pretend server for tests.
2. Sign-in, notes, settings and members, in English and Indonesian.
3. The three apps, their icons and versions.
4. Real devices: a note crossing between Android, iOS and macOS, and edits made with the network off.
5. CI on Linux, macOS and Windows, guide and skill.
