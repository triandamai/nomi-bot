# Nomi organization platform: target architecture

## Decision direction

Keep three conceptual layers, with one source of execution truth:

1. **Nomi product** — organization, membership, departments, projects, team/agent discovery, Studio, and user experience. Local mode currently uses NomiBot's Rust engine and SQLite; a small future Rust service will expose shared API and Postgres state.
2. **NomiBot runtime** — authoritative Rust commands, authorization, task/execution state, provider/tool dispatch, memory, workflow recovery, events, and artifacts. The service hosts or reuses this core; it does not reimplement orchestration.
3. **Nomi v2 intelligence** — importable, versioned definitions for agent personas, crews, delegation strategies, creative playbooks, and evaluations.

Nomi v2's current backend is also Rust, but it must not become a second orchestration engine. UI and remote clients issue commands and render snapshots/events; they do not decide permissions, assign work, retry jobs, or own execution state.

## Proposed component flow

```mermaid
flowchart TD
    Clients["Nomi web, desktop, mobile"]
    Product["Thin Nomi Rust API/service"]
    Core["NomiBot Rust command, event and execution core"]
    Domain["Organization, project, task, approval, artifact domain"]
    Runtime["Execution coordinators and runtime adapters"]
    Providers["Provider accounts and model/runtime registry"]
    Tools["Capability, tool, skill, MCP registries"]
    Store["Postgres shared domain state and binary artifact storage"]
    Intelligence["Nomi v2 versioned agent and crew packages"]

    Clients -->|"versioned commands, snapshots, events"| Product
    Product -->|"host/reuse core; no duplicate orchestration"| Core
    Core --> Domain
    Core --> Runtime
    Runtime --> Providers
    Runtime --> Tools
    Domain --> Store
    Runtime --> Store
    Intelligence -->|"validated definitions only"| Domain
```

The user selected a small Rust service backed by Postgres for shared organization/project data and specified that the backend will be provided later. The Phase 1 local domain runs in NomiBot's current Rust engine and SQLite store; it does not claim hosted multi-user access. The future service should host or reuse NomiBot's engine/domain code and expose the canonical API; it must not reimplement orchestration. Do not move business logic to TypeScript/Kotlin/Swift.

## Canonical domain ownership

| Concept | Canonical owner | Notes |
| --- | --- | --- |
| Organization, organization membership, Department | Rust domain core | Authorization is checked outside the LLM; membership and department scope are persisted and audited. |
| AgentDefinition | Reusable configuration registry | Versioned personality, role, instructions, defaults, and permitted capabilities; no credentials or runtime state. |
| AgentInstance | Project/runtime domain | A configured participant bound to an organization/project context and execution policy. It is not a copy of the reusable definition. |
| CrewDefinition / CrewMembership | Reusable collaboration config + project participant relation | Strategy and membership are separable; remix creates a new definition/version and does not inherit accounts or grants. |
| Project, ProjectParticipant | Rust domain core | Owns shared context, task graph, executions, approvals, and deliverables. Keep project-level and org-level visibility explicit. |
| Task, TaskDependency, Execution | Rust execution state | Commands create/assign/cancel; events record state transitions with IDs, correlation, causation, idempotency key and schema version. |
| ProviderKind / ProviderAccount / Model / Runtime | NomiBot provider/runtime boundary | Provider kind is protocol identity; accounts own endpoints and credential references; models are provider-scoped IDs; runtime adapters remain independent. Persist runtime installations only when users can discover/configure them. No inference that a subscription conveys API access. |
| Capability / Tool / Skill | NomiBot registry and policy layer | Capability describes adapter abilities; authorization and sandbox policy run before tool invocation, not in a prompt. |
| Memory | NomiBot storage with explicit scope | Distinguish user, organization, department, project, agent and execution scope; define retention, sharing and authorization before retrieval. |
| Artifact / ArtifactVersion | Rust domain + binary storage | Metadata, owner, MIME/type, storage locator, provenance, version lineage, input/output links, preview, approval and export. Binary payloads stay outside the event log. |
| Workflow / Approval / PermissionPolicy | Rust domain and execution | Durable, inspectable state machines; human approval is a first-class transition. |

Do not add a new abstraction if an existing NomiBot type already covers the behavior; evolve and version it instead.

## Integration boundary

- Treat NomiBot as the runtime nucleus. Preserve deterministic command validation/application and adapt it with domain context rather than embedding product rules in views.
- Treat Nomi v2 as the source of intelligence and product-learning inputs. Import only well-defined, reviewed agent/crew/skill/configuration data through a schema-versioned package or migration adapter.
- A Nomi v2 agent package contains no provider credentials, personal memory, executable plugin payload, or inherited permission grant. Import is a preview/review step; execution capabilities require explicit re-grant.
- Use a single canonical Rust command/event API for clients, including remote/mobile. Event delivery may be push-based, but durable state and recovery must work without a connected UI.
- Keep org/project domain IDs in the command/task/artifact context and verify tenant/project authorization at the engine boundary.
- Keep binaries in a storage service/filesystem/blob store; events contain metadata and references, not base64 assets.

## Persistence and recovery direction

The selected direction is a Postgres-backed Rust service for canonical shared organization/project state. NomiBot local mode now uses SQLite (schema v13) for its local organizations, projects, plans, artifacts, automations, and crew packages; retain it for standalone use rather than dual-writing one shared organization into SQLite and Postgres. Remote clients will use the future service as the shared source of truth; an offline cache/outbox is a client projection, not a second authority.

As recorded in ADR 0003, do not invent a Postgres adapter or over-general ORM before the owner provides the future service. When it is available, define the narrow persistence seam needed to reuse NomiBot's deterministic command/event and execution core, then author and test Postgres migrations against actual service requirements.

Acceptance criteria for the service persistence: tenant isolation, migrations, event durability, command idempotency, concurrency/lease recovery, backup/restore, artifact storage references, desktop/mobile compatibility, and documented behavior when a client is offline. Record schema and API contracts before implementation.

## Security and licensing gates

- Never pass credentials into model prompts, client-visible events, artifact metadata, or unredacted logs. Persist encrypted secrets via the existing secret-store patterns or a clearly approved equivalent.
- Tool permission, filesystem, shell, and network policies are evaluated by Rust before dispatch. Plugins, templates, imported skills and crew packages are untrusted.
- Keep approval state in durable storage and make approved operations idempotent and attributable.
- Require renewed authorization when importing an agent/crew; never inherit provider accounts or permissions.
- The requested target license for the combined Nomi product and new backend is MIT. Existing NomiBot PolyForm Noncommercial and Nomi v2 Elastic License 2.0 source is not automatically relicensed by this direction; verify contributor/copyright provenance and secure the necessary rights before changing license notices or redistributing reused code.
