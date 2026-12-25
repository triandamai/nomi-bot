# ADR 0012: Keep provider model discovery separate from execution capabilities

- **Status:** Accepted.
- **Decision owners:** NomiBot maintainers.

## Context

Provider model-list endpoints and CLIs expose different, incomplete metadata. Some return model identifiers only; some return context limits or provider-specific supported-method strings. A model-list response is not a reliable, portable declaration that a model can use tools, accept images, or perform a particular capability through every account, region, API version, and runtime.

Phase 3 needs a reliable connection and model-selection path. Phase 4 introduces the capability registry and production adapters.

## Decision

- Phase 3 model discovery is a connection check and model catalog for the configured provider account/runtime. The app surfaces local credential availability separately from endpoint/runtime success.
- Retry is allowed after a discovery error; concurrent and already-loaded requests remain deduplicated unless explicitly forced.
- NomiBot will not infer feature support from model names, marketing aliases, or one provider's metadata shape.
- Capability negotiation and any provider-specific feature metadata belong to Phase 4's versioned capability registry and adapters. Adapters must report only verified support and may return “unknown.”
- Discovery tests use mock HTTP servers, fixture CLI output, and fake stores. Live authentication, account entitlement, quota, platform keychain behavior, and production terms remain maintainer/user verification items.

## Alternatives considered

1. **Normalize model features in Phase 3 using guessed mappings.** Rejected: names and feature support change, and false positives can cause runtime failures or unsafe tool delegation.
2. **Require all providers to expose one common capability endpoint.** Rejected: most existing provider APIs and local runtimes do not offer one.
3. **Move model discovery to Phase 4.** Rejected: connection and model selection are needed to configure provider accounts before capability adapters exist.

## Consequences

- Phase 3 can close with tested catalog, health/error, selection, and retry behavior without making unverified feature claims.
- Phase 4 must keep adapter capability metadata versioned, account/runtime aware, and independently testable.
