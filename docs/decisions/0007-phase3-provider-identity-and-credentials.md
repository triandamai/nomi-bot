# ADR 0007: Phase 3 provider identity and credential boundary

- **Status:** Accepted for the first Phase 3 security slice.
- **Decision owners:** Nomi product maintainers.

## Phase 3.1 inventory

- `ProviderKind` identifies protocol/vendor families; `ProviderConfig` currently combines that identity with a connection URL, default model, account credential reference, and an optional inline credential.
- `AgentProfile` separately stores `provider_id` and `model_id`. Runtime selection is stored on the agent, while ACP CLI authentication is owned by the external CLI.
- Native LLM adapters exist for Anthropic, Gemini, OpenAI-compatible APIs, and fake test providers. Ollama and OpenAI-compatible local endpoints share the OpenAI-compatible adapter; LM Studio is configured through that path. DeepSeek and OpenRouter are also supported.
- Provider credentials are routed through `SecretStore` during normal engine updates, but `providers.api_key_inline` exists in SQLite and the provider snapshot returns it. A legacy upsert can therefore persist and expose a credential.
- There is no first-class provider-account or model catalog. A CLI subscription/runtime is not equivalent to API access and must remain separately authenticated.

## Decision

Preserve `ProviderKind`, `ProviderConfig`, `AgentProfile.provider_id`, and `AgentProfile.model_id` as the existing wire/runtime boundary while Phase 3 adds explicit account and model concepts incrementally. Do not make clients or the LLM adapters own orchestration.

First close the client-facing credential leak: provider inline keys are inputs only. The engine writes new values into `SecretStore` under the supplied reference or a stable provider-scoped reference and verifies the value can be read back before reporting success; SQLite upserts clear the inline column, and provider reads/snapshots never return inline key material. Engine startup loads legacy inline keys into `SecretStore`; it clears their SQLite copies only when the injected store explicitly reports secure persistence and every value can be read back after writing. With an ephemeral or failing store, the legacy SQLite copy is retained to avoid erasing a key that would otherwise be lost, while reads still redact it.

## Alternatives considered

1. **Drop the inline field and database column immediately.** Rejected for this slice: it would discard existing user's credentials before they can be migrated to their configured `SecretStore`.
2. **Keep returning inline values for desktop convenience.** Rejected: a client-facing snapshot is not a secret store, and remote/event/log consumers could leak the key.
3. **Replace all provider/runtime settings in one migration.** Deferred: the current agent/provider clients depend on the existing configuration. First make credential handling safe, then introduce provider accounts, auth methods, runtime descriptors, and model catalogs with explicit compatibility mapping.

## Scope and consequences

- `ProviderConfig.api_key_inline` remains a backward-compatible command input but is not persisted or included in provider query results.
- Existing inline values are loaded into SecretStore on engine startup. If a custom provider lacks a secret reference, a stable provider-scoped reference is assigned. Legacy SQLite copies are only cleared after the host confirms secure persistence.
- SecretStore encryption and persistence are provided by the host implementation; this change does not claim encryption when a host injects an in-memory store. Current desktop and daemon hosts use an in-memory store, so they do not yet satisfy secure credential persistence.

## Implementation update

Desktop and daemon hosts now use the OS credential manager through `KeyringSecretStore`; see ADR 0010. The original migration-only SQLite retention/readback rule remains in force. The platform keychain itself still requires real macOS, Windows, and Linux smoke testing.
- This slice does not claim subscription authentication, connection health, model discovery, or provider account normalization complete.

## Acceptance criteria

- Provider reads and snapshots never contain inline credentials.
- New upserts clear any previously stored inline value.
- A new credential is not reported as saved unless SecretStore returns the same value on readback; errors do not include the credential.
- On startup, legacy inline credentials are loaded into SecretStore and redacted from provider reads. Their SQLite copies are removed only for stores that explicitly claim secure persistence and pass a readback check; writing occurs before clearing, so interruption before clearing is safe to retry.
- Existing provider adapter and local-provider defaults continue working without changing their authentication terms.
