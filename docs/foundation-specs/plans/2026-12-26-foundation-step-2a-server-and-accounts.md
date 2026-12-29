# Foundation Step 2A: Proto Script, Server and Accounts Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** One `.proto` file gives typed code in three languages, and a running server lets people sign up, sign in on several devices, and share a workspace.

**Architecture:** Every endpoint is a Protobuf `service`. The generated Rust trait decodes, routes and encodes, so the server has one HTTP route for all features. Accounts and workspaces are the first two services. Nothing here depends on the MQTT broker, which is step 2B.

**Tech Stack:** Rust 1.98.1, axum 0.8, sqlx 0.9, prost 0.14, protox 0.10, redis 1.8, jsonwebtoken 12, argon2 0.6, lettre 0.11; Postgres 17, Redis 8; Wire 7.2.2; Buf and protobuf-es; Node 22.

**Spec:** `docs/superpowers/specs/2026-12-26-app-foundation-design.md`, sections 3, 4, 6.1 and 11

## Global Constraints

- Branch from the newest staging branch, one PR for this plan.
- Tests first. Integration tests use real Postgres and Redis, never fakes. Docker must be running.
- Features depend on `core`, `auth` and `realtime`, never on each other or on `server`.
- Responses carry a stable error key, never text for the screen. No secrets, codes, tokens or email addresses in logs.
- Ids are UUIDv7 as text. Times are `int64` milliseconds.
- The script is a shortcut. Nothing may check whether it was used to create a file.

## Review Focus

1. A refresh answer is lost on a bad connection: the retry within 60 seconds still works and the person stays signed in. Task 4.
2. An old refresh token is used later than that: treated as stolen, so that device is signed out. Task 4.
3. Asking for a code or a reset for an unknown address answers the same as for a known one, in about the same time. Task 3.
4. Redis is down: sign-in with a password and all reads still work; asking for a code answers `try_again`. Tasks 2 and 3.
5. The last owner leaves or is removed: refused, so a workspace never ends up without an owner. Task 5.

## Decisions to check while reading

| Decision | Why |
|---|---|
| Generated code for all languages lives in `proto/gen/`, committed | One place to look, and the apps can be added later without moving it |
| Password sign-in gives tokens directly. Emailed codes confirm a new address, sign in without a password, and reset one | Fewer steps than Nomi, which emails a code on every password sign-in |
| Access tokens last 15 minutes, and each request also checks that the device is still signed in | Remote sign-out works at once |
| Refresh tokens change on every use and last 30 days from the last one | A copied token is noticed |
| Limits: a code lasts 10 minutes, 5 tries, one per minute, 10 per hour per address | Same as Nomi |

## Files

| Path | Responsibility |
|---|---|
| `scripts/proto`, `scripts/proto.mjs` | `new`, `gen`, `check`, `decode` |
| `proto/*.proto`, `proto/buf.yaml`, `proto/package.json` | Schemas, lint rules, TypeScript generator |
| `proto/codegen/` | Rust program that writes messages and handler traits |
| `proto/gen/rust/` | Crate `foundation-proto`, used by backend and SDK |
| `proto/gen/kotlin/`, `proto/gen/typescript/` | Generated clients |
| `backend/crates/{core,auth,mail,test-support,server}` | As in the spec |
| `backend/features/workspaces` | Workspaces, members, invitations |
| `backend/migrations/` | One file per change, named by timestamp |
| `infra/compose.yml` | Postgres and Redis for development |
| `.github/workflows/{proto,backend}.yml` | CI |

---

### Task 1: Proto script

**Files:** Create `scripts/proto`, `scripts/proto.mjs`, `proto/{buf.yaml,package.json,common.proto,notes.proto}`, `proto/codegen/**`, `proto/gen/**`, `.gitattributes`, `.github/workflows/proto.yml`; Test `proto/tests/proto.test.mjs`, run with `npm run test:proto`

**Interfaces:**
- Produces `trait NotesHandler { type Context; type Error: From<prost::DecodeError>; async fn create(&self, ctx: &Context, request: CreateNote) -> Result<Note, Error>; …; async fn dispatch(&self, ctx, method: &str, payload: &[u8]) -> Result<Option<Vec<u8>>, Error> }`, where `None` means an unknown method. Futures are `Send`, so axum can run them.
- Produces Kotlin `class NotesClient(calls: ProtoCalls)` with one suspend function per method, and TypeScript messages plus the service description.
- `common.proto` holds `ErrorBody { string key; map<string, string> details; }`.

- [ ] **Step 1: Failing tests**, run against a temporary copy of `proto/`

```js
proto('new', 'orders').code === 0 && proto('new', 'orders').code === 1       // the second changes nothing
proto('new', 'Orders').code === 1 && proto('new', '../x').code === 1
proto('gen', 'orders', '--kotlin')      // first line of orders.proto: '// generate: kotlin'; no TypeScript file
proto('gen', 'orders')                  // reuses that choice; running twice leaves no git diff
proto('gen', 'orders', '--rust-only')   // removes the Kotlin it generated earlier, and only that
proto('gen', 'orders') with no saved choice and no terminal  // code 1, lists the flags, writes nothing
a duplicate field number                // code 1, names the file; earlier output untouched
proto('check')                          // 0 when current; 1 after editing a .proto, naming the feature
proto('check')                          // 1 when a field is renumbered compared with the staging branch
decode(encode(note)) prints title: "Beli kopi"
kotlin: a non-optional text or number field has no default value; base_version becomes baseVersion
```

- [ ] **Step 2:** `npm test`. Expected: FAIL, script not found.
- [ ] **Step 3:** Write it, starting from the tested spike. Generate into a temporary folder and move into place only when every language succeeded. The Wire compiler is fetched once into `~/.cache/foundation`, with its version and SHA-256 fixed in the script; a wrong hash stops with an error. Only the languages chosen need their tools, and a missing tool is named with how to install it.
- [ ] **Step 4:** `npm test`, and `cargo test` in `proto/gen/rust`: the bytes `0a24…2001` recorded by the spike decode to the same note. Expected: PASS.
- [ ] **Step 5:** `proto.yml` runs `scripts/proto check` when `proto/**` or the script changes. Mark `proto/gen/**` as `linguist-generated`.
- [ ] **Step 6:** Commit `feat(proto): generate Rust, Kotlin and TypeScript from one file`.

### Task 2: Server core

**Files:** Create `backend/Cargo.toml`, `backend/crates/{core,test-support,server}/**`, `infra/compose.yml`, `backend/.env.example`, `.github/workflows/backend.yml`

**Interfaces:**
- Produces `AppError { NotFound, Forbidden, SignedOut, Conflict(&'static str), Invalid { key, field }, Limited { retry_after }, TryAgain, Internal(anyhow::Error) }`, which becomes a Protobuf `ErrorBody` with the matching HTTP status. `Internal` is logged with a request id and answers only `internal`.
- Produces `trait Feature { fn name(&self) -> &'static str; async fn call(&self, ctx: &RequestContext, method: &str, payload: &[u8]) -> Result<Option<Vec<u8>>, AppError>; }`. The server holds one list of features, and `POST /api/{feature}/{method}` serves them all.
- Produces `Limiter::hit(key, max, window) -> Result<(), AppError>` on Redis, and `test_support::app() -> TestApp` with its own database and Redis prefix.

- [ ] **Step 1: Failing tests:** `GET /healthz` is 200 with Postgres up and still 200 with Redis down. An unknown feature or method is 404 with key `not_found`. A broken payload is 400 `invalid_request`. A body over 1 MiB is 413 `too_large`. A panic or database error answers `internal` with none of its text. The limiter refuses call 4 of 3, allows it after the window, and answers `TryAgain` when Redis is down. A missing setting stops start-up and names every missing one.
- [ ] **Step 2:** `cargo test --workspace`. Expected: FAIL.
- [ ] **Step 3:** Implement. Requests time out after 30 seconds. Shutdown finishes running requests. Migrations run at start-up under a lock, so two servers can start together.
- [ ] **Step 4:** `cargo test --workspace`, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check`. Expected: PASS.
- [ ] **Step 5:** `backend.yml` runs the same against real services, and builds the Docker image.
- [ ] **Step 6:** Commit `feat(backend): add server core`.

### Task 3: Accounts

**Files:** Create `proto/accounts.proto`, `backend/crates/{auth,mail}/**`, one migration

**Interfaces:**
- Tables `users(id, email unique, name, password_hash null, email_confirmed_at)`, `devices(id, user_id, name, platform, last_seen_at, signed_out_at, push_token null)`, `refresh_tokens`. Email is compared without regard to capitals.
- Service `Accounts`: `SignUp`, `RequestCode`, `SignInWithCode`, `SignInWithPassword`, `ResetPassword`, `Refresh`, `SignOut`, `Me`, `UpdateMe`, `ListDevices`, `SignOutDevice`. Sign-in methods return `Session { access_token, refresh_token, user, device_id }`.
- Produces `RequestContext { user_id, device_id, request_id }` and `Mailer`, with SMTP and a test mailbox. Without SMTP settings, development prints the email to the console; a production start refuses to run.

- [ ] **Step 1: Failing tests**
  - Sign up, read the code from the test mailbox, confirm, call `Me`. Before confirming, password sign-in answers `email_unconfirmed`.
  - A wrong code five times ends that code, even for the right answer afterwards. An expired or used code is refused. Two correct answers sent at once sign in once.
  - `RequestCode` and `SignUp` for known and unknown addresses give identical answers; the owner of an existing account gets an email saying so.
  - A second code within a minute answers `limited` with the seconds left. The 11th in an hour is refused.
  - Wrong password and unknown email give the same key and both run argon2. Ten failures for one address in 15 minutes slow further tries.
  - Resetting a password signs out every device. A password under 10 characters is refused.
  - With Redis down, password sign-in works and `RequestCode` answers `try_again`.
- [ ] **Step 2:** Run. Expected: FAIL.
- [ ] **Step 3:** Port password hashing, the timing guard and code handling from Nomi. Codes are stored hashed in Redis; attempts are counted with one atomic script.
- [ ] **Step 4:** Run everything from Task 2, step 4. Expected: PASS.
- [ ] **Step 5:** Commit `feat(auth): add accounts and emailed codes`.

### Task 4: Devices and tokens

**Interfaces:** Produces the request check that turns an access token into a `RequestContext`, and `sign_out_device(tx, user_id, device_id)`, which step 2B extends to the broker.

- [ ] **Step 1: Failing tests**
  - A refresh returns a new pair, and the old refresh token repeated within 60 seconds also succeeds.
  - The old one after 60 seconds signs that device out, and its newest token stops working too. Other devices are unaffected.
  - Ten refreshes at once with one token leave one device with working tokens.
  - Signing out a device makes its access token fail on the next request, with key `signed_out`.
  - One person can't list or sign out another person's devices; the answer is `not_found`.
  - A token with a changed payload, another secret, or `alg: none` is refused.
- [ ] **Step 2:** Run. Expected: FAIL. **Step 3:** Implement, storing only token hashes. **Step 4:** Run all. Expected: PASS.
- [ ] **Step 5:** Commit `feat(auth): rotate refresh tokens and sign devices out remotely`.

### Task 5: Workspaces

**Files:** Create `proto/workspaces.proto`, `backend/features/workspaces/**`, one migration

**Interfaces:**
- Tables `workspaces(id, name, personal, change_seq bigint default 0)`, `memberships(workspace_id, user_id, role, primary key (workspace_id, user_id))`, `invitations(id, workspace_id, email, role, token_hash, expires_at, accepted_at)`. Roles: `owner`, `admin`, `member`.
- Service `Workspaces`: `List`, `Create`, `Rename`, `Members`, `Invite`, `AcceptInvitation`, `ChangeRole`, `RemoveMember`, `Leave`.
- Produces `auth::require_member(db, user_id, workspace_id, at_least: Role) -> Result<Role, AppError>`, used by every feature.

- [ ] **Step 1: Failing tests**
  - Signing up creates one personal workspace, in the same transaction. It can't be left or shared.
  - Someone outside a workspace gets `not_found` from every method, not `forbidden`, so ids can't be probed.
  - A member can't invite. An admin can invite members but can't create or remove owners.
  - An invitation works once, for its own address only, for 7 days.
  - The last owner can't leave, be removed or be demoted, even when two owners leave at the same moment.
- [ ] **Step 2:** Run. Expected: FAIL. **Step 3:** Implement; lock the workspace row for role changes. **Step 4:** Run all. Expected: PASS.
- [ ] **Step 5:** Commit `feat(workspaces): add members, roles and invitations`.

### Task 6: Prove it and write it down

- [ ] **Step 1:** Start `infra/compose.yml` and the server. With a small Node script that uses the generated TypeScript, sign up, confirm, create a workspace, invite a second person and accept. Expected: every call succeeds.
- [ ] **Step 2:** Write the `backend-rust` skill and `docs/adding-a-feature.md` from the code as built, with the manual path first. Add the skill to the list in `tests/plugin.test.mjs`, remove `backend/` and `proto/` from its `PLANNED` list, and update the repo map in `AGENTS.md`.
- [ ] **Step 3:** `npm test`, all backend checks, `actionlint`. Expected: PASS.
- [ ] **Step 4:** Commit `docs(backend): explain how to add a feature`. With the owner's yes, open the PR. Expected: all checks green on GitHub.

**Done when** step 1 works on a clean checkout and the PR is green.

## Changed while building

- **An account is only made together with a correct emailed code.** `SendCode` always emails a code, whether or not the address has an account. `SignUp`, `SignInWithCode` and `ResetPassword` each use one up. So there are no unconfirmed accounts, and nobody can set a password on someone else's address in advance.
- **Invitations have no secret link.** Accepting needs a signed-in person with the invited address, which is already proven. `MyInvitations` and `CancelInvitation` were added.
- `RequestContext` is `{ request_id, signed_in }`, and methods call `ctx.user()?`, because signing up has no user yet.

## Next: step 2B

Its plan is written once the broker is chosen. First task: prove, on the real broker, that it refuses another workspace's topic, any publish from an app, a client id that isn't the token's, and an expired token, and that it can disconnect a device on request. Then the change log, safe retries, deletions, and `notes`.
