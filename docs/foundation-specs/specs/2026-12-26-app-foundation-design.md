# App foundation: design

Date: 2026-12-26. Status: approved 2026-12-26, then amended with the wire format (6.1) and the retry and deletion rules (5.1). Written in the Nomi repo because the new repo doesn't exist yet; it moves there as the first commit.

Items marked **[call]** are choices made while writing, not things you asked for. Change any of them.

## 1. Intent

Your next product needs a Rust backend, native apps on Android, iOS and desktop, and a Svelte website, with live updates over MQTT. Nomi already proved most of the parts. This project extracts them into one clean repo, so new work starts at features and UI.

**Goals**

- One repo that builds, tests and runs all four parts, with a small sample feature working end to end.
- The way Nomi is worked on (branches, reviews, tests, design taste, CI) carried over as rules, skills and a plugin.
- An optional generator for the repetitive layers of a feature.

**Non-goals**

- AI agents, chat, projects, payments, admin pages, the crew and mascots.
- Changing Nomi, or sharing code with it at run time.
- Push notifications (section 5 explains the consequence).

**It has failed if**

- the generator becomes the only comfortable way to add a feature;
- generated code is locked, or a later run overwrites your edits;
- adding a feature means editing one giant file, as with Nomi's `engine.rs` (4,297 lines) and `app.rs` (2,136 lines).

## 2. Approaches

| | Gain | Cost |
|---|---|---|
| **A. Clean skeleton, proven parts moved in (you chose this)** | No AI leftovers, one module per feature, every part tested as it arrives | More work up front: realtime and the SDK engine are restructured |
| B. Copy Nomi and delete | Runs sooner, keeps every small fix | Chat runs through `nomi-server` and `engine.rs`; inherits 104 migrations |
| C. Shared libraries for both apps | One copy of the code | Each change risks breaking Nomi |

You also chose **direct MQTT** over Nomi's WebSocket gateway: the Rust SDK connects to the broker, with topic permissions in a login token.

## 3. Repo

```
backend/
  crates/core         config, errors, Postgres, Redis, app state, idempotency
  crates/auth         accounts, workspaces, devices, access/refresh/broker tokens
  crates/realtime     change log, publisher, topic names
  crates/mail, storage, test-support
  crates/server       the binary: HTTP + embedded worker
  features/<name>     one crate per feature
  migrations/         one file per change, named by timestamp
sdk/
  crates/core         command, event, snapshot and error types; no I/O
  crates/engine       HTTP, MQTT, SQLite, outbox, sync, event broker
  crates/ffi          the UniFFI surface; does not grow per feature
  features/<name>     one crate per feature
apps/
  androidApp, desktopApp, iosApp
  shared/{core,driver,sdk,designsystem,app}
  shared/feature/<name>
web/                  SvelteKit site and web design system
proto/                one .proto per feature, the source of types in every language
templates/feature/    what the generator copies from
plugins/foundation/   rules and skills, installable in other repos
infra/                docker compose, broker config
scripts/, .github/, .githooks/, AGENTS.md, DESIGN.md
```

- **Name [call]:** placeholder `foundation`, package `app.foundation`, folder `~/Projects/app-foundation`. `scripts/rename.mjs` changes the name, package ids and bundle ids once you have the real one.
- **Migrations by timestamp [call]:** Nomi numbers them (`0104_…`), so two branches can take the same number.
- **Fresh dependency versions [call]:** Nomi is on axum 0.7 and sqlx 0.7, and must pin Rust because of sqlx. The new repo starts on axum 0.8 and sqlx 0.9. Gradle, Kotlin, Compose and UniFFI versions stay as Nomi has them, since that combination works.

## 4. Backend

**Accounts.** Email and password, emailed sign-in code, password reset, refresh tokens tied to a device, device list with remote sign-out. Google sign-in moves over last and stays off until its keys are set **[call]**.

**Workspaces [call].** Every person gets a personal workspace and can belong to more. Feature data belongs to a workspace. Nomi's model works this way, and adding it later means touching every table and topic.

**Inside a feature crate:** `routes.rs` → `service.rs` (rules, permissions) → `repo.rs` (SQL). `lib.rs` exposes a router and the feature's name. Features depend on `core`, `auth` and `realtime`, never on each other or on `server`.

**Writes** are commands with an id chosen by the client, and are safe to retry (section 5.1). This closes a gap Nomi documents, where a retried message can be sent twice.

**Redis [call on usage].** Rate limits, emailed codes, and short-lived caches. Nothing is stored only in Redis if losing it would lose user data. If Redis is down, caches are skipped and code requests ask the person to try again.

**Errors** follow Nomi's rule: responses carry a stable internal key, the clients turn it into plain words, and no status number or key reaches the screen.

## 5. Realtime

**Broker: RMQTT 0.24** (MIT, written in Rust), chosen by the owner on 2026-12-27. EMQX was dropped because its licence may not allow free use in a product offered to others, and RabbitMQ because we found no way to tie a token to a device. The risk is that one person has written most of RMQTT. Only `infra/broker/`, the token's claims and one small client in `crates/realtime` depend on the choice.

Tests against the real broker found one hole: in 0.24.0 a device's last will skips the topic rules (fixed upstream, not released yet). So **a message through the broker is only a hint** and never holds content. A device that hears one asks the server, which checks membership. A forged hint costs one request.

**Tokens.** `POST /api/realtime/Token` returns a JWT with a 15-minute life **[call]**, signed with its own secret. It names the user, fixes the MQTT client id to the device id, and lists the allowed topics. The broker denies anything not listed.

| Topic | Carries |
|---|---|
| `user/{user_id}/events` | device signed out, membership changed |
| `workspace/{workspace_id}/events` | changes to feature data |

- Apps may only subscribe. All writes go over HTTP, so validation lives in one place. Only the backend publishes.
- The SDK fetches a new token and reconnects before the old one expires.
- Signing out a device, or removing someone from a workspace, also disconnects them through the broker's API. If that call fails, access ends when the token expires, at most 15 minutes later.

**Not losing changes.** Broker queues are limited and can drop messages, so MQTT is only the signal and Postgres is the record:

1. A write adds a row to `changes` in the same transaction, with the next sequence number for that workspace. The number comes from a counter on the workspace row, which keeps order equal to commit order.
2. A worker publishes the newest number of each workspace, `Signal { seq }`, through the broker's HTTP API. No token can publish.
3. The SDK asks `realtime/Changes` for what came after the last number it has, both on a signal and after reconnecting.

If a device is further behind than the log is kept (30 days **[call]**), the server says so and the SDK does a full reload (section 5.1).

### 5.1 Retries and deletions

The aim: any command or change can arrive twice, late or out of order, and every device still ends up the same. Deleted data never comes back by accident.

**Sending a command more than once**

- The client creates the command id (UUIDv7) once and keeps it in the outbox until the server answers.
- The server stores the id, a hash of the payload, and its answer in the same transaction as the write. A repeat gets the stored answer. Two copies arriving together are serialised by a unique key, so only one runs.
- The same id with a different payload is refused, since that is a client bug.
- Temporary failures store nothing, so a retry runs normally.
- Stored answers are kept 30 days **[call]**. Later repeats are still safe, because creates use a client-made record id, updates check the version, and deletes can repeat.

**Receiving a change more than once.** The SDK applies a change only if its version is newer than the local one, and saves its place in the log in the same SQLite transaction.

**Deleting**

- A delete is a change like any other: new version, new log entry, `op = delete`. Devices that were offline get it when they catch up.
- The server hides the record at once and writes a tombstone: workspace, feature, record id, version, time. Content is erased for good after 30 days **[call]**. Until then a `restore` command can bring it back with a new version.
- Tombstones stay as long as the workspace does. They hold no content, and they stop a very late retry from recreating a deleted record.
- The device also keeps the id and version of what it deleted, so an older change arriving late can't bring it back.

| Situation | Result |
|---|---|
| Same record deleted on two devices | Both succeed |
| Edited offline on one device, deleted on another | The delete wins. The edit is refused, and the unsent text is kept so the app can offer "save as new" |
| Create retried after the record was deleted | Stays deleted; the retry gets the first answer or "deleted" |
| Created and deleted offline before any sync | If the create was never attempted, both leave the outbox. Otherwise both are sent, in order |
| A record that others refer to is deleted | Optional references are cleared; records that require it are deleted too. Each one gets its own log entry **[call]** |
| Person removed from a workspace | The SDK erases that workspace's local data and unsent commands |

**Full reload.** Used when a device is too far behind, or its local data was cleared or damaged:

1. Read the workspace's current sequence number.
2. Download all live records in pages.
3. Remove local records the server didn't return, except those with an unsent create.
4. Apply changes made since the number in step 1, then send the outbox.

Step 3 is how a device that was offline for months learns about deletions. If the local database itself is lost, commands that were never sent are lost with it; nothing the server accepted is.

**Closed apps.** Phones stop the MQTT connection when an app is in the background. Users will see changes when they reopen it, but alerts to a closed app need FCM and APNs. The device table has room for push tokens; sending is left out.

**Website.** It uses the same tokens over MQTT on secure WebSocket, through `mqtt.js`.

## 6. Client SDK

> Changed on 2026-12-27: the apps now send commands and watch answers, and the SDK also keeps accounts, workspaces and unsaved text. See [offline-first](2026-12-27-offline-first-design.md). Where the two differ, that one counts.

The pattern stays as in Nomi: **command** in, **event** out, **snapshot** to read.

- `core` defines a `Feature` trait: its name, how to run a command, answer a snapshot, and apply a server change. The engine holds a list of features and routes by name. There is no central command enum.
- The FFI passes Protobuf bytes (section 6.1). A new feature never changes the FFI.
- One SQLite database per account. A command writes locally and queues in the outbox in one transaction, so the screen updates at once and offline works.
- Records get their id on the device (UUIDv7), so something created offline can be edited before it syncs.
- **Conflicts [call]:** each record has a version. An update based on an old version is refused; the SDK fetches the server's copy, marks the command failed and emits a conflict event for the UI. Deletes don't check the version; section 5.1 covers them. While a record has unsent edits, incoming changes to it wait. Several offline edits to one record are sent in order, each taking the version the previous one returned.
- Records are stored as they are in one table, so a feature needs no local SQL.
- Tests use the real broker, so MQTT has no trait for fakes. All of it is in one file.

### 6.1 Wire format: Protobuf, made easy to write by hand

Status: approved 2026-12-26.

Commands, snapshots, events, HTTP bodies and MQTT messages all use Protobuf. You write messages and a `service` in one file, and never touch an envelope or bytes:

```proto
// proto/notes.proto
message CreateNote { string id = 1; string title = 2; optional string body = 3; bool pinned = 4; }

service Notes {
  rpc Create(CreateNote) returns (Note);
  rpc Delete(DeleteNote) returns (Deleted);
}
```

**The script**

| Command | Does |
|---|---|
| `./scripts/proto new orders` | Writes a small starter `proto/orders.proto`. Never overwrites |
| `./scripts/proto gen orders` | First run asks which languages: Rust is always on, Kotlin and TypeScript are tick boxes. Later runs reuse the choice |
| `./scripts/proto gen orders --kotlin` | Chooses without asking; also `--typescript`, `--all`, `--rust-only` |
| `./scripts/proto gen` | Regenerates every file |
| `./scripts/proto check` | Used by CI: fails if generated code is out of date or a change would break old apps |
| `./scripts/proto decode orders.CreateOrder <file>` | Prints a message as readable text |

The choice is saved as one line in the file, `// generate: kotlin, typescript`, and can be edited there.

**What you call and implement**

```kotlin
notes.create(id = newId(), title = "Beli kopi", pinned = true)   // Kotlin: a plain function
```
```rust
impl NotesHandler for NotesService {                             // Rust: fill in the functions
    async fn create(&self, ctx: &Ctx, request: CreateNote) -> Result<Note> { … }
}
```

- Leaving out a required field, or forgetting to implement a function in Rust, is a compile error.
- Decoding, encoding and routing by name are generated.
- **Generated code is committed**, as Nomi does with its Kotlin tokens. Your editor and searches see it, and building the apps needs no extra tools. It is marked generated so pull requests collapse it.
- Only this code is regenerated. Handlers, screens and SQL are in other files and are never touched.
- `scripts/feature new` calls this script; it is not needed to use it.

**Ids are plain text,** not 16 raw bytes, because raw bytes are awkward in Kotlin and in logs. This gives up some of the size gain. Bytes, measured in Rust with made-up notes:

| | JSON | Protobuf, text ids (chosen) | Protobuf, raw ids |
|---|---|---|---|
| Create command | 471 | **296** | 236 |
| MQTT change | 108 | **59** | 39 |
| 500 notes | 158,034 | **103,067** | 83,067 |
| 500 notes, gzipped | 32,414 | **33,000** | 28,499 |

So small messages shrink by 37–45%, and a gzipped list is about the same as JSON. MessagePack and CBOR were measured too: smaller than JSON, larger than Protobuf with raw ids, and they would still need types written three times. The main gains are one definition for three languages, and that commands waiting offline stay readable after an app update.

**Tried in a throwaway project (2026-12-26):** `prost` 0.14, Wire 7.2.2 with Kotlin 2.4.21, and `protobuf-es`. The same command produced identical bytes in Rust, Kotlin on desktop, Kotlin on the iOS simulator, and TypeScript, and each read Rust's reply. The iOS device target compiles. Android was not built. Generating one file for all three languages took about 2 seconds.

**Known rough edges**

- TypeScript gets 64-bit numbers as `bigint` (`1n`). The web client converts versions and times to `number`.
- Field numbers must never be reused or renumbered. `proto check` enforces it.
- The script needs Java, Node and Rust. App and web developers who don't edit `.proto` files don't need it.

## 7. Apps

- Compose Multiplatform for Android, iOS and desktop, with Koin, Navigation 3 and the convention plugins from Nomi.
- `driver` wraps the SDK with typed commands and flows, plus a fake for screen tests. Screens never call UniFFI directly.
- Each feature is a Gradle module with a ViewModel and screens.
- Included screens: sign in, code, password reset, home shell, settings (profile, devices, theme, language), and the sample feature.
- The design system comes from Nomi's `v4` Compose files, without chat, projects, aura or mascots.

## 8. Website

- SvelteKit on Cloudflare Workers, as Nomi's `frontend-new`, keeping its adapter-node build for local browser tests.
- Public home page, sign-in pages, a signed-in shell, and the sample feature with live updates. It works online only: no offline outbox **[call]**.
- Access and refresh tokens stay in httpOnly cookies on the server. The browser only receives the broker token.
- Components come from `$lib/ui`: tokens, primitives, and the auth, settings, dialog and shell pieces. A `/ds` page shows them all.

**One set of tokens.** `web/src/lib/ui/tokens.css` is the source, and Nomi's script generates the Kotlin constants from it. CI fails if they differ. Prefix `--nv-*` becomes `--ui-*`; the emerald accent stays until you choose a brand colour **[call]**.

Text ships in English and Indonesian on both web and apps **[call]**.

## 9. Generator

```
./scripts/feature new orders --fields "title:text, total:money, paid:bool, note:text?"
```

**Writes by default:** the `.proto` file, migration, backend crate, SDK crate, typed Kotlin driver, and tests for each. **Only when asked:** `--ui compose`, `--ui web`, `--ui all`. `--only backend` limits the layers, and `--dry-run` lists files without writing.

**Field types:** `text`, `int`, `money`, `bool`, `date`, `datetime`, `enum(a|b)`, `ref(feature)`. A trailing `?` makes it optional. `money` is whole minor units, never a decimal.

**How it stays optional**

- It runs once per feature. The output has no "do not edit" header and no link back to the template.
- It refuses to start if any target file exists, and never overwrites.
- Registering a feature is one line in each of a few list files. The generator adds it; by hand, you add it yourself. If you've reshaped a list so it can't find the spot, it prints the line for you to paste.
- `docs/adding-a-feature.md` describes the manual path, and nothing in CI checks how a feature was made.

It is a Node script with no dependencies **[call]**, like Nomi's other scripts.

**The sample, `notes`** (`title:text, body:text?, pinned:bool`), is generated and then polished by hand. It is the reference to read, and can be deleted. CI also generates a throwaway feature using every field type, then builds and tests it, so the templates can't rot.

## 10. Rules, skills and plugin

`plugins/foundation/` holds the source. `.claude/` and `.agents/` link to it, so the repo and the installable plugin never differ.

| From Nomi | Here |
|---|---|
| Strict TDD, no test bypass | Kept as is |
| No AI attribution, with its hook and CI check | Kept |
| No raw error codes, mobile-adaptive components, 4px grid, final visual gate | Kept, paths updated; extended to Compose screens |
| `nomi-design-taste`, `attention-to-detail`, `product-design-rules`, `DESIGN.md` | Kept, with crew, mascot and brand parts removed |
| `v4-design-system-only` | Becomes "use the repo's one design system" |
| Backend boundary for frontend branches | Kept, for `web/` and `apps/` |
| Workers compatibility | Kept for `web/` |
| Portal board, `.flow.json` story captures | Left out: both depend on Nomi's own tools **[call]** |

**New skills:** `ship` (branches, PRs, tags) in step 1. `backend-rust`, `realtime`, `client-sdk`, `compose-ui`, `svelte-ui` and `add-feature` are each written in the step that builds what they describe.

**Third-party skills [call].** Nomi bundles many design skills from other authors, and only three folders carry a licence file. The plugin includes only your own skills. The rest are listed with where to install them.

## 11. Branches and CI

Same flow as Nomi:

- Work branches from the newest `staging/X.Y.Z` and its PR goes back there. `pr-base.sh` finds it, and direct pushes to `staging/*` and `release/*` are blocked.
- `scripts/cut-staging.sh` creates the next staging branch, which Nomi does through Desk.
- Tags deploy: `vX.Y.Z-stagingN` to staging, `vX.Y.Z` to production, `apps-vX.Y.Z` builds the apps.

| Workflow | Does |
|---|---|
| `pr-policy`, `no-ai-attribution` | Base branch, backend boundary, attribution |
| `proto` | `scripts/proto check`: generated code is current, no breaking schema changes |
| `backend` | fmt, clippy, tests against real Postgres, Redis and the broker, coverage floor |
| `sdk` | fmt, clippy, tests |
| `apps` | Tests, then Android, iOS, and desktop builds on three systems |
| `web` | Type check, design lint, unit and browser tests, Workers build |
| `generator` | Generates, builds and tests a throwaway feature |
| `staging`, `release`, `apps-release` | Backend image to Shipyard, website to Cloudflare, app artifacts |

Each runs only when its files change. Deploy jobs are skipped until their secrets exist, so a new repo is green from the start.

## 12. Order of work

Each step ends with something that runs, and gets its own plan.

1. **Repo and rules:** layout, hooks, branch scripts, policy workflows, rules and skills. *Done when* a test PR passes and one aimed at `main` fails.
2. **Backend and broker,** in two plans. 2A: the `proto` script, server, accounts and workspaces. 2B: broker, change log, commands and `notes`. Together: the `proto` script, accounts, workspaces, change log, tokens, `notes`. *Done when* the real broker refuses another workspace's topic and an expired token, a write reaches a subscriber, and a command sent twice, or twice at once, runs once.
3. **SDK:** engine, outbox, sync, `notes`. *Done when* notes edited offline by two clients sync against the real backend with no loss or duplicate, and every row of the table in 5.1 has a passing test.
4. **Apps:** shells, design system, sign-in, `notes`. *Done when* it runs on an Android emulator, an iOS simulator and macOS, with changes crossing between two of them live. Windows and Linux are built in CI only.
5. **Website:** design system, sign-in, `notes`. *Done when* the visual gate passes at all sizes in both themes.
6. **Generator:** templates taken from the finished `notes`. *Done when* a generated feature passes every test unedited, and one made by hand passes the same checks.
7. **Delivery:** deploy workflows, Google sign-in, rename script, plugin packaging, README. *Done when* a rename leaves everything green.

The generator comes late so its templates copy code that already works.

**Tried first, in step 2 or 3, because a surprise would change the design:** the broker's token rules on the pinned release, and `rumqttc` over TLS using `ring` on iOS and Android. Wire with this Kotlin version is already confirmed, except on Android.

## 13. Left to the builder

Table columns, endpoint shapes beyond those above, retry timings (Nomi's are a good start), module-internal structure, and test layout.

## 14. Decided and still open

- Approved: feature data belongs to a workspace; the website is public pages plus a signed-in app; the plugin contains only your own skills.
- Open, not blocking: the real name, and the licence. Nomi uses Elastic License 2.0 in your name; the new repo has no licence file until you choose.

Sources for the broker section: [EMQX access control lists](https://docs.emqx.com/en/emqx/latest/access-control/authn/acl.html), [EMQX licensing FAQ](https://www.emqx.com/en/content/license-faq), [EMQX 5.8 end-of-life notice](https://www.emqx.com/en/news/a-notice-on-the-emqx-5-8-open-source-version).
