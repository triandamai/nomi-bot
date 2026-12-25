# ADR 0016: Artifact previews, exports, and project roles

## Status

Accepted and implemented in local mode.

## Context

ADR 0015 left previews, exports, role policy, and blob recovery open, and artifact commands trusted whatever participant ID the caller sent.

## Decision

- Previews are bounded to 4,000 characters, mask probable secrets, and return text only as text. SVG and HTML are shown as source because they can carry scripts.
- Exports keep the original bytes or render Markdown to script-free HTML. Each export records who, when, which version, format, size, and SHA-256.
- A version with an unresolved or declined review cannot be exported.
- Project roles decide who may write, export, and approve. `viewer` can only read. Only people who are owner, admin, lead, or reviewer can approve; agents never can. Unknown roles may contribute but not approve.
- Paired devices can act only as the host's local owner. The gateway refuses commands and queries that name anyone else.
- Blob recovery deletes only files that no version references and that are old enough not to belong to a write in progress.

## Consequences

- Clients can review and deliver files without reimplementing policy.
- Hosted membership still needs real per-person sessions; one device maps to one local owner.

## Alternatives considered

- **Trust participant IDs from remote clients:** rejected because any paired device could approve its own work.
- **Render HTML and SVG in the app:** rejected because agent output is untrusted.
