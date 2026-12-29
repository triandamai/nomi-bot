---
name: realtime
description: How writes are made safe to repeat and how devices hear about changes. Use when a feature writes data, deletes or restores records, or when touching the broker, its tokens, topics or the change log.
---

# Safe writes and live updates

## The path of a change
1. The app sends a command with an `x-command-id` it keeps until it gets an answer.
2. `once` runs it in a transaction. A repeat gets the stored answer.
3. `changes::record`, in the same transaction, gives the change the workspace's next number and puts a signal in the outbox.
4. A worker passes the signal, which is only a number, to the broker.
5. Devices call the `Changes` method for what came after their last number, then fetch those records from the feature.

## Rules
- **A signal is a hint.** Never put content or anything private in one, and never act on it without asking the server. A device's last will can forge one, because of a bug in RMQTT 0.24.
- Everything that writes goes through `once`. The exceptions are signing in, whose answers contain tokens and must not be stored, and commands that send email, because `once` may roll back. Make those harmless to repeat in another way.
- `changes::record` is the last step. Every other writer in the workspace waits from there to the commit.
- After changing who is in a workspace, call `outbox::signal_user`, and `outbox::disconnect_user` when someone lost access.
- Only the server publishes, through the broker's API. No token may ever allow publishing.

## Records that sync
- The device makes the id (UUIDv7).
- `version` starts at 1 and goes up with every change, including delete and restore.
- An update carries `base_version`. If it isn't the current one, answer `version_conflict`.
- Deleting keeps the row and sets `deleted_at`. Deleting twice succeeds. Updating or creating it again answers `deleted`.
- Erase the content after 30 days in `clean_up`, and keep the row.
- `Get` takes ids, for fetching what changed. `List` comes in pages, for a full reload.

`backend/features/projects` does all of this. Copy its tests too.

## The broker
Its config is in `infra/broker/`. The topic rules are tested against the real image in `backend/crates/realtime/tests/broker.rs`. Run those before upgrading it, and read what they say about known gaps.

In production, put TLS in front of ports 1883 and 8080, and keep port 6060 private: it can publish to everyone.
