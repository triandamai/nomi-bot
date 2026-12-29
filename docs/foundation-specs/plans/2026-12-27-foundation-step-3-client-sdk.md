# Foundation Step 3: Client SDK Plan

**Goal:** Apps read and write on the device, offline too, and every device ends up the same.

**Spec:** `docs/superpowers/specs/2026-12-26-app-foundation-design.md`, sections 5.1 and 6.

## Decisions

- **One function.** `call(feature, method, bytes)` with the server's own messages. The generated Kotlin clients work as they are, whether the SDK or the server answers.
- **Records are stored as they are,** in one table with their id, workspace and version. The design had SQL migrations for each feature. Without them a feature is one file, and an older app keeps the fields it doesn't know until it edits the record. The cost: lists are filtered in Rust, which is fine for thousands of records in a workspace and not for hundreds of thousands.
- **Two copies of a record,** the server's and the one on screen, so a refused edit can go back and nothing flickers.
- **`foreign_version`** is the newest version made by someone else. An edit conflicts only if it is based on something older than that, so nobody conflicts with their own typing.
- **`sync`** is a service the SDK answers itself: status, and changes that were refused, with the text.
- **Restore needs a connection.** The device keeps no deleted text.
- **Signing out** erases the device, also offline. If the server ends the session, unsent work stays for when the same person signs in again.
- **TLS** is rustls with ring and Mozilla's roots. It was tried against a public HTTPS site and a public MQTT broker, and refuses a self-signed certificate. A company's own certificate authority isn't trusted.

## Tasks

1. `sync.proto`, engine, `notes`, and the Kotlin surface.
2. Tests with whole devices: live updates, two devices offline, lost answers, every row of the table in 5.1, sessions, and a damaged database.
3. Tests of each order in which answers and changes can arrive.
4. Builds for Android, iOS and the simulator; CI, guide and skill.
