# Offline-first apps: plan

Spec: `docs/superpowers/specs/2026-12-27-offline-first-design.md`. Each task starts with a failing test and ends with its suite green.

1. **Schemas.** Events and `Here`/`Choose` in `sync.proto`, `note_drafts.proto`, reads marked, `watch…` in generated Kotlin, optional id in `workspaces/Create` with a server test.
2. **SDK border.** `send`, `watch`, `unwatch`. *Tests:* `SAVED` comes before `DONE`, and both have the app's id; a refused command says why; a watch reports now, after a change here and after a change elsewhere, and is quiet when nothing changed; ending it ends the reports.
3. **Accounts and workspaces offline.** *Tests:* everything opens offline after a restart; a name changed offline shows at once and arrives; a workspace made offline can be worked in and isn't erased by a sync halfway; leaving a workspace erases its kept answers too.
4. **Undo.** *Tests:* undone before it was sent sends nothing; undone after it was sent; unsent edits come back; a note never sent comes back.
5. **Drafts.** *Tests:* saved after a pause, once; survives a crash; conflict, both choices, and reopening; deleted elsewhere; closing without a title.
6. **Apps.** `Driver` and the pretend server on `send`/`watch`; notes, settings, members and problems without logic of their own.
7. **Generator, skills, guide, spec.** The generated feature uses the same parts; its CI job stays green.
8. **Whole.** All suites, and the desktop app started and used with the server stopped.
