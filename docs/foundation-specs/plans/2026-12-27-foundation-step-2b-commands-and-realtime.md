# Foundation Step 2B: Commands, Changes and Realtime Plan

**Goal:** A write is safe to send twice, and every device that may see it hears about it within a second.

**Spec:** `docs/superpowers/specs/2026-12-26-app-foundation-design.md`, sections 5 and 5.1. The broker is RMQTT 0.24, chosen by the owner on 2026-12-27.

## What testing the broker showed

| Rule | RMQTT 0.24.0 |
|---|---|
| Another workspace's topic, wildcards and shared subscriptions are refused | Holds |
| An app can't publish | Holds for normal messages. **A last will gets through**, to any topic. Fixed upstream in rmqtt#534 on 2026-10-08, not released yet |
| A token only works for its own device, secret and purpose | Holds |
| An expired token is refused | Up to 60 seconds late |
| A token without an end is refused | **No.** Only our server signs tokens, and it always sets an end |
| A connection ends with its token | A few seconds late |
| The backend can disconnect a device | Holds. It could reconnect until its token ends, at most 15 minutes |

**So the broker is never trusted with content.** A message is only `Signal { seq }`: "there are changes up to this number". The SDK then asks the server over HTTP, which checks membership again. A forged signal costs one extra request. `tests/broker.rs` pins the last will gap and fails once a new release closes it.

## Design

- `core::once(db, ctx, work)` runs a command in one transaction with its id, payload hash and answer. The id comes in the `x-command-id` header, so messages stay free of it.
- `core::outbox` holds signals and disconnects, written in the same transaction as the change. One worker delivers them, then removes them. If the broker is down they wait.
- `core::changes::record` takes the next number from the workspace row and writes to `changes`. The row stays locked until commit, so numbers follow commit order.
- The worker publishes and disconnects through the broker's HTTP API, so the backend needs no MQTT connection and **no token exists that can publish**.
- `Realtime` service: `Token` for the broker, `Changes` after a number. `reload` is true when the log no longer reaches back that far.
- A deleted record keeps its row with `deleted_at` and a new version. After 30 days its content is erased and the row stays as the tombstone. No separate table is needed.
- An hourly clean-up removes stored answers and log entries older than 30 days.
- The backend reaches the broker over a private network without TLS. Apps use TLS, which a proxy in front of the broker provides.

## Tasks

1. Broker image, tokens, and tests against the real broker.
2. `once`: a repeat gets the first answer; two at once run once; the same id with another payload is refused; a failure stores nothing.
3. Change log, outbox, worker and the `Realtime` service: a write reaches a subscriber; an outsider gets `not_found`; a broker that was down delivers afterwards; signing out and removal disconnect the device.
4. `notes`: create, update, delete, restore, list, get, each checked against the table in 5.1.
5. Clean-up, smoke test, guide and `realtime` skill.
