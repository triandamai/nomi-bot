# ADR 0010: Store provider credentials in the operating-system keyring

- **Status:** Accepted.
- **Decision owners:** Nomi product maintainers.

## Context

Provider accounts need credentials that survive process restarts without storing secret values in SQLite, event payloads, snapshots, prompts, or logs. The existing `SecretStore` interface allows host-specific implementations, but the desktop and daemon previously injected process-local memory storage.

## Decision

- Desktop and daemon hosts use the platform credential manager through the `keyring` crate: Apple Keychain, Windows Credential Manager, and Secret Service on Linux.
- The canonical data-directory path scopes each NomiBot keyring service. The path and individual secret references are SHA-256 hashed before becoming credential-manager metadata.
- There is no plaintext-file or SQLite fallback. If the operating-system keyring cannot initialize, the store reports that secure persistence is unavailable and does not read, write, or delete secrets.
- Credential writes remain verified by readback at the engine boundary. Legacy SQLite credential copies are cleared only after a successful secure-store write/read round trip.
- Tests inject a fake credential backend to cover namespacing, read/write/delete behavior, unavailable-store behavior, and migration gating. They do not claim to verify each operating system's real keychain.

## Alternatives considered

1. **Persist credentials in an encrypted application file.** Deferred: a file-encryption design still needs a securely managed root key and would duplicate platform key management.
2. **Persist credentials in SQLite.** Rejected: database backups and event/storage access would then expose credential material.
3. **Keep process-local memory only.** Rejected for desktop and daemon because credentials would disappear after restart.
4. **Silently fall back to plaintext when the OS keyring is unavailable.** Rejected: it violates the credential-protection boundary and makes security depend on runtime conditions users may not see.

## Consequences

- Linux deployments need an available, unlocked Secret Service implementation. Headless systems without one must configure a supported secure host store before provider credentials can be saved.
- Platform CI can compile the adapters and fake-backend tests can verify the engine contract, but release verification still needs a real keychain smoke test on macOS, Windows, and Linux.
- Users can continue to use non-secret local providers such as Ollama without a keyring.
