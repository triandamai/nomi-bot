# ADR 0014: Store versioned artifact metadata in SQLite and bytes by content hash

- **Status:** Accepted.
- **Decision owners:** NomiBot maintainers.

## Context

Phase 4 needs artifacts that belong to projects, retain immutable versions and provenance, and can be checked for integrity without putting binary content in the event log. The repository is local-first and already owns its data directory through `nomibot-storage`.

## Decision

- Persist artifact identity, project, owner, kind, current version, media type, SHA-256, byte length, provenance and version-to-version input lineage in SQLite schema v6 (with review records added in v7).
- Persist bytes under `data_dir/artifacts/sha256/<prefix>/<sha256>`. The key is generated from the bytes; callers cannot choose filesystem paths. Writes stage a temporary file and rename it into place. Reads validate the stored key and recompute the hash.
- Append `ArtifactCreated` and `ArtifactVersionCreated` metadata events in the same SQLite transaction as their corresponding rows. Event payloads include metadata and hashes, never artifact bytes.
- Require the artifact owner to participate in the project for creation; require the acting participant to belong to the project for new versions, listing, metadata reads, and content reads. All project participants currently receive the same artifact read access. This is membership validation, not a replacement for role-based permissions or approval policy.
- Keep the Rust storage API independent of creative providers. Adapters and clients will use it through engine commands rather than deciding workflow state in the UI.

## Engine integration follow-up

Command schema v4 exposes create, revision, download, and approval operations through the Rust engine. Binary payloads are capped at 4 MiB to keep the initial command contract bounded. The engine publishes envelopes returned from the same storage transaction rather than re-querying the event log after a write. Snapshot queries cover project artifact lists, artifact metadata/review detail, versions, and review lists.

The participant ID is still caller-supplied in command and query payloads. Membership validation is not authentication. Do not expose these artifact commands through the remote gateway until a gateway-authenticated session or equivalent trusted principal is passed into dispatch.

## Alternatives considered

1. **Store bytes in SQLite or event payloads.** Rejected because it bloats database/event replication and complicates previews and exports.
2. **Let callers choose artifact paths.** Rejected because path traversal and arbitrary filesystem writes would be unnecessary risk.
3. **Treat the filesystem and SQLite as one atomic transaction.** Not possible with the existing storage stack. A crash or database failure after blob promotion can leave an unreferenced content-addressed blob; garbage collection is a follow-up.

## Consequences and limits

- Identical content shares a blob while each artifact version retains separate ownership, provenance and lineage.
- Reads detect accidental or malicious content changes by hash.
- This slice does not yet provide role-specific access, soft deletion, garbage collection, size quotas, streaming uploads, preview generation, approval state, export metadata, or engine/UI workflow commands.
- The storage gate checks membership for the supplied participant ID; it does not authenticate that ID. Engine integration must bind the ID to a trusted session or agent runtime, then apply role policy and size limits before exposing this API to agents or clients.
