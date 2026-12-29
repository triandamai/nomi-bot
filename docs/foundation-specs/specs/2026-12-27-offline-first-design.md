# Offline-first apps: design

Status: approved 2026-12-27.

The apps open and work without a connection. All logic, storage and syncing are in the Rust SDK. A screen sends commands and shows what the SDK reports, as with Telegram's library. Nomi's native app is the reference: commands out, events in, snapshots kept fresh. There Kotlin decides when to read a snapshot again. Here the SDK does.

Goals: every screen opens offline with what was last known; nothing typed is lost; no sync, conflict or saving logic in Kotlin.
Not goals: the website, which stays online; syncing files; push messages to closed apps.

## Approaches
| | For | Against |
|---|---|---|
| **Watched answers (chosen):** a screen names a query, the SDK sends its answer now and after every change | No merging in Kotlin, and it can't miss a change | Sends a whole list again when one record changes |
| One event per changed record, exactly like Telegram | Small events | Every screen keeps, merges and sorts its own copy |
| Now: "something changed, read again" | Exists | The screen decides when to read, and needs the logic we want to move |

## What crosses the border
| Function | Does |
|---|---|
| `send(id, feature, method, request)` | Runs a command. Returns at once |
| `watch(id, feature, method, request)` | Reports the answer of a read now and whenever it changes |
| `unwatch(id)`, `set_active(active)` | |

The app makes the ids, so an event can't arrive before the app knows what it is about. A command's id is also what makes it safe to send twice, so it stays the same up to the server.

Events:
- **`CommandUpdate`:** `SAVED` (on this device, and sent when possible), `DONE` (nothing more will come) or `REFUSED` with a key. The first two carry the result.
- **`WatchUpdate`:** the new answer, or why there is none yet.
- **`SyncStatus`:** as before.

A read has the comment `// Can be watched.` in its schema. (Protobuf has an option for this, but adding it to a released method counts as a breaking change.) Only those get a `watch…` function in Kotlin.

## What works offline
| At once, sent later | Needs a connection |
|---|---|
| Everything about notes, including undoing a deletion | Signing in |
| Changing your name | Inviting, joining, leaving |
| Creating a workspace, and working in it | Changing roles, removing people, signing out another device |

The right column stays online on purpose: the app mustn't say that someone was removed while they still have access.

- Reads of accounts and workspaces show the last known answer, and ask again when the connection returns and after an own change.
- Name changes and new workspaces are commands in the outbox. Until the server has them, they are laid over the last known answer, so there is no second copy to repair.
- `workspaces/Create` takes an optional id made on the device. The website doesn't send one.
- Undo: the device keeps what it deleted for 30 days, as the server does. If the deletion was never sent, both disappear from the outbox and earlier unsent edits come back. Otherwise a `Restore` is queued.

## Unsaved text
`note_drafts` is answered on the device only, like `sync`.
- Every change of the text goes to the SDK, which stores it right away and saves the note half a second after the last one, when the screen closes, or when the app goes to the background.
- After a crash the text is still there and is saved at the next start.
- If someone else changed the note, the draft says `conflict` and keeps both versions until the person chooses, also after closing the screen.
- Each change has a number. The screen ignores reports older than its last change, so typing never jumps.
- A note without a title gets its first line as title when the screen closes, instead of being lost.

The chosen workspace and the order of notes also move to the SDK. Theme and language stay in the app: they are about the screen.
