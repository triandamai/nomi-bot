# Foundation Step 5: Website Plan

**Goal:** A website with the same account, notes and settings as the apps, that shows changes from other devices as they happen.

**Spec:** `docs/superpowers/specs/2026-12-26-app-foundation-design.md`, section 8.

## Decisions

- **SvelteKit 3 and Svelte 5**, with styles written by hand on `tokens.css`. No styling or component library.
- **Texts are plain TypeScript.** Indonesian has the type of English, so a missing text doesn't compile. No translation library.
- **Tokens never reach a script.** The browser calls the website, and the website calls the server. The browser only gets the short-lived broker token.
- **One tab holds the live connection.** The broker allows one per device, and a browser is one device. The others hear about changes from that tab.
- **Signals only say that something changed.** Pages then ask the server again.
- **Controls wait until the page's script runs,** without looking different. Otherwise a press on a slow phone is lost, or empties the form.
- **Cloudflare's new config file, `cloudflare.config.ts`,** since the current SvelteKit adapter no longer reads `wrangler.jsonc`.
- **Lists show at most the newest 1,000 notes.** Searching finds the rest.

## Tasks

1. Sessions, typed calls and live updates, each with tests.
2. Components, the `/ds` page, and a test for the design rules.
3. Home, sign-in, notes, settings and members, in English and Indonesian.
4. Browser tests against the real server, on Node and in Cloudflare's runtime, with every screen drawn at five widths and both themes.
5. CI, guide and skill.
