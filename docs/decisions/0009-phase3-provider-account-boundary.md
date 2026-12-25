# ADR 0009: Phase 3 provider, account, model, and runtime boundary

- **Status:** Accepted for the incremental provider-account slice.
- **Decision owners:** Nomi product maintainers.

## Context

`ProviderConfig` currently combines a provider family, endpoint, default model, enabled state, and credential reference. `AgentProfile` separately stores `provider_id`, `model_id`, and `runtime_kind`; runtime adapters already implement the `AgentRuntime` interface. This is sufficient for the current single-account-per-provider UI, but it conflates provider identity with a user's configured connection and makes multiple accounts ambiguous.

## Decision

- Treat `ProviderKind` as the existing provider identity/protocol family. Do not add a second provider catalog entity until a concrete user-managed catalog is needed.
- Add `ProviderAccount` as the persisted, user-owned connection: stable account ID, provider kind, endpoint override, selected default model ID, authentication method, credential reference, and enabled state.
- Keep `ProviderConfig` as a compatibility DTO for existing commands, desktop state, and snapshots. Storage maps it to/from `ProviderAccount`; the new account table is authoritative. Agent `provider_id` continues to identify the configured account in this compatibility slice.
- Add `Model` as a provider-scoped model descriptor. Agent `model_id` remains the selected provider-specific identifier; model discovery and capability metadata remain separate follow-up work.
- Keep runtime identity separate from provider/account identity using the existing `AgentRuntimeKind`, `AcpFlavor`, and `AgentRuntime` adapter boundary. Do not add a persisted `Runtime` row until users can configure or discover runtime installations independently.
- Move existing provider rows into `provider_accounts` with a versioned migration. Legacy inline credentials remain in a migration-only column until a host proves a secure `SecretStore` write/read round trip; new writes never populate that column. Clients receive credential references only through the existing compatibility DTO, never credential values.

## Alternatives considered

1. **Keep one `ProviderConfig` per provider family.** Rejected as the long-term model because it cannot represent multiple configured accounts without overloading identity.
2. **Add a separate persisted provider catalog now.** Deferred: `ProviderKind` already supplies the protocol identity and a mutable catalog would duplicate that source of truth.
3. **Persist runtime installations alongside provider accounts.** Deferred: native and ACP runtime selection is already modeled separately, while per-user installation discovery/configuration has no storage consumer yet.
4. **Delete legacy inline credentials during schema migration.** Rejected: desktop and daemon currently inject an in-memory secret store, so clearing the only durable copy would lose credentials on restart.

## Acceptance criteria

- Existing provider rows migrate without losing account IDs, endpoint settings, default model IDs, enabled state, credential references, or recoverable legacy credentials.
- New account APIs persist independent provider accounts and the existing `ProviderConfig` command/snapshot shape remains compatible.
- Account list/detail APIs never return inline credential values; credential references remain distinct from the credential itself.
- Provider identity, model identity, and runtime adapter selection are represented separately without duplicating existing runtime abstractions.
- Migration, compatibility conversion, and credential-redaction behavior are covered by tests.

## Scope and consequences

- This slice does not implement OAuth, subscription-runtime authentication, durable encrypted credential storage, model discovery, or capability negotiation.
- The legacy `provider_id` field on `AgentProfile` remains account-scoped until a separately versioned agent schema can rename it safely.
- The SQLite migration temporarily retains legacy credential material in a clearly named migration-only column for hosts that cannot yet persist secrets securely.

## Implementation update

The host credential boundary is now implemented through the OS keyring adapter in ADR 0010. The desktop still exposes a provider-family-oriented editor; supporting multiple saved accounts in the UI is tracked with the unified client work rather than changing the compatibility command or snapshot shape mid-migration.
