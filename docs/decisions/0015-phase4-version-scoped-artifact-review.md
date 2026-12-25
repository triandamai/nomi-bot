# ADR 0015: Version-scoped artifact review

## Status

Accepted for the Phase 4 storage/domain slice.

## Context

Artifacts are immutable, versioned deliverables, but Phase 4 needs a durable human-review record before clients can safely present an approval workflow. Review state must identify the exact bytes under review, survive restart, and be auditable without placing user notes or binary content in the event log.

## Decision

- Persist each artifact review request against one existing `(artifact_id, version)` in SQLite schema v7.
- Permit at most one review request per artifact version. A rejected deliverable must be revised into a new version before another review request; this prevents reopening the same unchanged version to erase a prior rejection.
- Allow a project participant, human or agent, to request review. Only an organization member who participates in the project can resolve it, and a human requester cannot approve their own request.
- Store the optional review note with the review record, not in the domain event. Append `ArtifactApprovalRequested` and `ArtifactApprovalResolved` events with identity, version, and decision metadata only.
- Require project participation when listing review records. Authorization remains outside the LLM, but this storage API accepts caller identity as an argument and does not authenticate it. Engine commands must bind it to a trusted session before exposing this API.
- Keep role-specific reviewer policies, UI/engine integration, previews, export metadata, and artifact recovery/garbage collection for later Phase 4 slices.

## Consequences

- Approval state is durable and tied to immutable artifact content; a new revision starts a distinct review history.
- Review notes are not copied to the append-only event stream.
- Storage supports request, read, and resolution semantics, but this is not yet an end-user workflow or a complete authorization boundary.
- Existing databases migrate from schema v6 to v7 by creating the review table and indexes without modifying artifact versions.

## Alternatives considered

- **Store approval state only in the event log:** rejected because clients need efficient current review state and note contents should not be broadcast through events.
- **Allow multiple requests for one version:** rejected because a new request after rejection could effectively clear the review outcome without changing the deliverable.
- **Put approval policy in the UI:** rejected because UI clients must not own authorization or domain decisions.
