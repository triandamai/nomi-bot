# NomiBot

Hybrid multi-agent workspace built on the Foundation architecture:

- **Shared Protocol (`proto/`)**: Protobuf schemas generated into Rust, Kotlin, and TypeScript via `scripts/proto gen`.
- **Cloud / Control Plane Backend (`backend/`)**: Rust Axum server (`POST /api/{feature}/{method}` Protobuf RPC), Postgres (`sqlx`), Redis, MQTT change signals, RustFS/S3 file attachments, and email auth.
- **Offline-First Client SDK (`sdk/`)**: Rust sync engine with local SQLite cache, outbox replay, realtime hints, and debug-only devtools.
- **Local Runtime & Worker (`runtime/`)**: Reusable agent runtime crates (`nomibot-core`, `nomibot-storage`, `nomibot-llm`, `nomibot-plugins`, `nomibot-agent`, `nomibot-scout`, `nomibot-engine`) plus `nomibot-worker` for executing local CLI/API runtimes against the backend.
- **Native GPUI Desktop (`desktop/`)**: Standalone GPUI workspace embedding the Foundation SDK and local `WorkerRunner`.
- **Mobile Apps (`apps/`)**: Compose Multiplatform Android & iOS apps using the shared `Ui*` design system (`Home`, `Projects`, `Crew`, `Scout`, `Plugins`, `Settings`).
- **Web App (`web/`)**: SvelteKit on Cloudflare Workers (`Home`, `Projects`, `Crew`, `Settings`, `Admin`, `/ds`).

## Quick Commands

```bash
# Start local services (Postgres, Redis, broker, storage, mail, Google stand-in)
docker compose -f infra/compose.yml up -d --wait --build

# Repo checks & codegen
npm test
npm run test:proto
./scripts/proto check
node scripts/tokens.mjs --check

# Rust workspaces
cd backend && cargo test --workspace
cd sdk && cargo test --workspace --features devtools
cd runtime && cargo test --workspace
cd desktop && cargo test

# Compose Multiplatform tests
cd apps && ./gradlew desktopTest

# SvelteKit web checks
cd web && npm test && npm run check && npm run build
```

## License

NomiBot is licensed under the **PolyForm Noncommercial License 1.0.0** — see [LICENSE](LICENSE) for full terms.

It is source-available and free for personal, educational, and noncommercial use. Commercial use requires a separate commercial license from Trian Damai (`@triandamai`).
