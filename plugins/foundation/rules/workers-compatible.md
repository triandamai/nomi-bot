# Workers-Compatible Server Code

The website runs on Cloudflare Workers with static assets.

- **No runtime `node:fs` in `web/`.** Bring files in at build time with Vite's `import.meta.glob`, and use libraries written in plain JavaScript.
- **Never block a page on the backend without a limit.** The Worker and the API run in different places. Give every server-side request a timeout, serve public status checks from a short edge cache, and stream secondary data instead of awaiting it.
- **No request waterfalls.** Don't chain `await event.parent()` with more requests. Start independent requests together.
- **Don't point `main` in the Workers config at a tracked source file.** The SvelteKit adapter overwrites it. Wrap the built worker instead.
- **Before finishing**, run the Workers build as well as the type check and unit tests. A page that works in the dev server can still fail there.
