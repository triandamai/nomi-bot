---
name: backend-rust
description: How the Rust backend is built and tested. Use when adding or changing anything in backend/, a database migration, or the server side of a feature.
---

# Backend in Rust

## Where things go
| Path | Holds |
|---|---|
| `backend/crates/core` | Settings, `AppError`, `RequestContext`, `Feature`, `once`, the change log, Redis, `Limiter` |
| `backend/crates/auth` | Accounts, devices, tokens, and `require_member` for workspace access |
| `backend/crates/realtime` | Broker tokens, passing changes to the broker, catching up |
| `backend/crates/mail` | `Mailer` and address checking |
| `backend/crates/server` | The program, the one HTTP route, and the list of features |
| `backend/crates/test-support` | A whole server for a test |
| `backend/features/<name>` | One crate per feature: `service.rs` for rules, `repo.rs` for SQL |
| `backend/migrations/` | One file per change, named `YYYYMMDDHHMMSS_what.sql` |

A feature may use `core`, `auth` and `mail`. It never uses another feature or `server`. Only tests use `test-support`.

## Every method
1. `ctx.user()?` comes first, unless the method is public.
2. `require_member(…, role)` comes before touching a workspace's data. Outsiders get `not_found`, so ids can't be probed.
3. Check the input. Name the field: `AppError::invalid("name_required", "name")`.
4. Write inside `once(&self.db, ctx, async |tx| …)`, which is one transaction and makes a repeat harmless. If it changes a workspace's data, finish with `changes::record`. See the `realtime` skill.
5. Lock the row that decides (`FOR UPDATE`) when the rule depends on other rows.
6. Never wait for email or another server while holding a lock.

## Errors
Return an `AppError`. Its key is stable, never shown on screen, and turned into words by the clients. Use `Conflict` when the request is fine but not right now, and let `?` handle Postgres and Redis. `Internal` is logged with the request id and tells the client nothing.

Never log passwords, codes, tokens or email addresses. Ids are fine.

## Postgres and Redis
- Bind every value. `AssertSqlSafe` is only for text put together from constants in the code.
- A migration that has reached staging is never edited. Add another one.
- Adding a column must work while the old server still runs: give it a default or allow null.
- Redis holds limits, codes and caches only. Decide what happens when it's down, and test it with `redis_down`.

## Tests
Write the failing test first, in `tests/`, through `app.call(…)`, with real Postgres and Redis. Cover the outsider, each role, and two requests at the same moment where order matters. To check a rule is really covered, break it and watch a test fail.

```bash
docker compose -f infra/compose.yml up -d --wait --build
```
```bash
cd backend && cargo test --workspace
```

Before finishing, also run `cargo fmt` and `cargo clippy --workspace --all-targets -- -D warnings`. Don't use `cargo fmt --all`: it rewrites the generated code in `proto/gen/rust`.
