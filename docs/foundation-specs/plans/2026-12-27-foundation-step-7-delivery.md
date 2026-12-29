# Foundation Step 7: Delivery Plan

**Goal:** a new project gets its own name with one command, deploys with a tag, and lets people sign in with Google. A rename leaves everything green.

**Spec:** `docs/superpowers/specs/2026-12-26-app-foundation-design.md`, sections 11 and 12.

## Decisions

- **One Google client for everything.** Apps open the website, which talks to Google and sends back a code. It works once, for two minutes, and only with a secret that never left the app.
- **Google's word counts only where it owns the address:** Gmail, or a company that uses Google for its email. Otherwise someone could open another person's account, so they get a code by email instead.
- **A stand-in for Google** in `infra/google`, so nobody needs keys to work on this or test it.
- **What has no secrets is skipped,** with a note on the run.
- **The website waits for the backend,** and both wait for their tests.
- **The broker isn't restarted by a release,** since that disconnects everyone.
- **Android isn't released without a key.** An app signed with another key can never be updated.
- **A rename changes what people, stores and servers see.** Crates and Kotlin packages keep their names, so that later improvements of this base can still be merged.

## Found on the way

- iOS asked "iosApp wants to sign in" instead of using the app's name.
- Cloudflare's tool can't build for staging, so the build and the deploy are two steps.

## Tasks

1. Google sign-in on the server, website, SDK and apps, tried on Android, iOS and in a browser.
2. `scripts/release.mjs`, the workflows for staging, production and the apps, and a guide.
3. `scripts/rename.mjs`, and every test after a rename in a throwaway copy.
4. README, skills and the plugin.
