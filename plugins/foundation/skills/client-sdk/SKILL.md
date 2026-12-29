---
name: client-sdk
description: How the Rust client SDK for the apps works. Use when adding a feature to the SDK, changing how the apps sync or work offline, or touching anything in sdk/.
---

# Client SDK in Rust

## How it works
This is the short version. `docs/how-sync-works.md` in this repo has retries, signals, conflicts and pages.

The SDK holds all logic. Screens send commands with the same messages as the server, and show what the SDK reports.

| Kotlin uses | What happens |
|---|---|
| `send(id, feature, method, request)` | Returns at once. Events with that id say `SAVED` on this device, then `DONE` or `REFUSED` with the reason. Commands run in the order they were made |
| `watch(id, feature, method, request)` | Events with that id carry the answer, now and whenever it is different |
| `unwatch(id)` | Stops them |

| The feature is | Its commands |
|---|---|
| In `features()` in `sdk/crates/sdk/src/lib.rs` | Read and change the data on the device. Changes are queued and sent when possible |
| In `services()` there | Are answered on this device only, such as `note_drafts` and `file_transfers` |
| `accounts` and `workspaces` | Reads answer with what was last known. Changing a name and creating a workspace are queued. The rest needs a connection |
| Not known to the SDK | Go to the server, and answer `offline` without a connection |
| `sync` | Are answered by the engine: status, the chosen workspace, and changes the server refused |

| Path | Holds |
|---|---|
| `sdk/crates/engine` | Storage, sending, syncing, tokens, the broker connection. Knows no feature by name |
| `sdk/features/<name>` | One crate per feature |
| `sdk/crates/sdk` | The list of features and the functions Kotlin calls. The tests are here |

## Adding a feature
Copy `sdk/features/projects`. Implement the generated handler, `Stored`, and `Feature`, then add a line to the list. No SQL is needed: records are stored as they are, and filtered and sorted in Rust. Sort here, not in the apps.

- Reading and writing go through `ctx.records::<Self>()`. Use `ctx.remote(…)` for what only works online.
- Check input with the server's rules and error keys, so mistakes show before anything is queued.
- `restore` undoes a deletion made on this device, also offline. For any other, ask the server.
- A command that isn't a create, update, delete or restore of one record belongs on the server only.
- Text someone is still writing belongs in a `Service`. `sdk/features/messages/src/drafts.rs` saves it after a pause, on closing, in the background and after a crash, and keeps both sides of a conflict.

- Files belong to `sdk/features/files`, for every feature. Its `file_transfers` copies, sends and fetches them outside the queue, so they never hold up other changes.

## Rules
- A listener never calls the SDK. Locks are held while it is told.
- Whatever changes the answer to a read calls `ctx.changed("orders")`. `ctx.records` already does.
- The app shows what is on the device. It never waits for the server to show an own change.
- A command keeps its id and its exact bytes once it has been attempted.
- Commands are sent in order. When one is refused, later ones for the same record go with it, and the text is kept as a problem.
- A change is applied only if its version is newer, in the same transaction as the place in the log.
- Never write a second task that applies changes. The one in `sync.rs` relies on being alone.
- Never log tokens, or the content of records.
- Release the server before the apps. An app with a feature the server doesn't have yet waits, and syncs nothing until it does.
- Leaving a workspace or signing out really erases the data. Tests look for it in the files.
- A released migration in `store.rs` is never edited. Add another.

## Tests
Whole devices against a real server and broker are in `sdk/crates/sdk/tests`. `device.server.network(…)` cuts the network or loses the answers. The order in which things arrive is tested in `sdk/crates/engine/src/store/tests.rs`.

```bash
docker compose -f infra/compose.yml up -d --wait --build
```
```bash
cd sdk && cargo test --workspace
```

Before finishing, also run `cargo fmt` and `cargo clippy --workspace --all-targets -- -D warnings`. Don't use `cargo fmt --all`: it rewrites the generated code in `proto/gen/rust`.
