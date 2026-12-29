---
name: svelte-ui
description: How the website is built with SvelteKit on Cloudflare Workers. Use when adding or changing a page, a shared component, a translation, live updates or anything else in the web folder.
---

# Website in Svelte

Read `DESIGN.md` for how things should look. Copy `web/src/routes/(app)/projects` for how they are built.

## Where things go
| Path | Holds |
|---|---|
| `web/src/lib/ui` | Everything visual that is shared: tokens, `primitives`, `blocks`, `shells`. The `/ds` page shows it all |
| `web/src/lib/features` | One folder per feature: its models, components and tests |
| `web/src/lib/api` | Typed calls, live updates, errors |
| `web/src/lib/i18n` | Every text, in English and Indonesian |
| `web/src/lib/server` | Sessions. The only place that sees a token |
| `web/src/routes` | Pages. They load, and put features on screen |

## Adding a page
1. Add its service to `web/src/lib/api/services.ts`.
2. Read in `+page.ts` with `reads(Orders, fetch)`. Wrap it in `needed` if the page is nothing without it, or `maybe` if the page can show why it's missing.
3. Call `depends('live:changes')` there, and the page reads again after every change by anyone. Members, workspaces and invitations use `live:account`.
4. Change things with `api.orders.create(…)`. It retries safely, since each call has its own id. Then `refresh('live:changes')` from `#lib/api/refresh.ts`. SvelteKit's own `invalidate` can lose a change while another page opens.
5. Add its texts to `en.ts` and `id.ts`. A missing one doesn't compile.

## Rules
- **Tokens stay on the website's server.** They are in cookies no script can read. The browser calls `/api/…` on the website, which adds the token. It only ever gets the short-lived token for the broker.
- **Errors are keys.** Calls throw `Refused`. Show `i18n.reason(refused.key)`, never the key. Use `Task` for the busy and failed states of a button.
- **Never wait on the server twice in a row** when both can be asked at once.
- **Check what changed while waiting.** After an `await`, read the state again. Someone may have typed or chosen something.
- **Controls do nothing until the page's script runs.** Shared ones wait for `ready` by themselves. A new control has to as well.
- One tab holds the live connection for the whole browser and tells the others. Don't open another one.
- The website works online only. What someone is writing is kept on screen and saved when the connection returns.

## Files
`web/src/lib/features/files` attaches files to any record: make a `RecordFiles`, and place `AddFiles` and `FileList`. `NoteEditor.svelte` shows how.

- The browser sends the bytes straight to storage. Uploads belong to the layout, so they go on while other pages are open.
- Link to `/files/<workspace>/<id>`, never to storage. Links to storage work for minutes, and this one always does.
- `STORAGE_URL` has to be the server's `S3_ENDPOINT`. Without it the content policy stops uploads, and nothing is offered.

## Components
- `shells` may use `blocks`, and `blocks` may use `primitives`. Never the other way.
- They take text and callbacks. No requests, no pages, no words of their own.
- Colors and sizes come from `tokens.css`. After changing it, run `node scripts/tokens.mjs` so the apps match.
- Add every new one to the `/ds` page. A test checks this, and the colors, spacing and layers.

## Tests
```bash
cd web && npm test && npm run check
```

The browser tests use a real server, broker and mailbox. Start them first, see the commands in `AGENTS.md`.

```bash
cd web && npm run build && npm run test:e2e
```

`npm run build:cloudflare && E2E_TARGET=cloudflare npm run test:e2e` runs the same tests in Cloudflare's own runtime. Do both before finishing.

`look.spec.ts` draws every screen at five widths in both themes into the `test-results` folder under `screens`, and checks for overflow, small targets and accessibility. Add new screens there, and **look at the pictures**.

## Settings
`web/cloudflare.config.ts` names the site for production and staging. `SERVER_URL` is where the Rust server is, and `STORAGE_URL` where files are.
