# ADR 0013: Bind capabilities explicitly to registered adapters

- **Status:** Accepted.
- **Decision owners:** NomiBot maintainers.

## Context

NomiBot already has a dynamic `ToolRegistry` for built-in, HTTP, WASM, script, and MCP tools plus a separate skills pipeline. The Phase 4 capability catalog needs to say which adapter can perform a capability, without becoming a second permission system or trusting names/descriptions supplied by untrusted plugins.

## Decision

- Keep tool registration as the source of truth. Core owns the typed capability IDs; `ToolRegistry` stores explicit capability-to-tool bindings and reports all known IDs with current availability and registered tool names.
- Built-in bindings are explicit in code: `run_command` provides `code.execute`; `edit_file`, `list_files`, `read_file`, and `write_file` provide `code.repository`.
- The registry contains the full initial capability ID vocabulary. Capabilities with no verified adapter remain unavailable; no model name, plugin manifest, MCP description, or skill text is treated as proof of support.
- Plugin/MCP adapters may be bound by trusted Rust integration code. External manifests and remote descriptions cannot self-authorize or gain capability bindings.
- A capability binding is descriptive metadata only. Runtime authorization, tool permissions, filesystem isolation, shell isolation, network policy, and approval checks remain enforced by their existing layers.

## Alternatives considered

1. **Infer capability IDs from tool names or descriptions.** Rejected because names are not a trust boundary and may be arbitrary or misleading.
2. **Create a parallel capability registry disconnected from tools.** Rejected because it would duplicate tool availability state and drift during registration/revocation.
3. **Treat a declared capability as permission to execute.** Rejected because capability discovery and authorization answer different questions.

## Consequences

- Users can distinguish a known capability from one currently backed by a registered adapter.
- Creative and remote capabilities remain unavailable until their adapters are implemented and tested.
- Phase 4 artifact lineage, binary storage, preview, approval, and export remain separate follow-up milestones.
