# ADR 0020: Signed crew packages

## Status

Accepted and implemented in local mode.

## Context

People should be able to share crews without sharing accounts, memory, or permissions, and should see what they install.

## Decision

- A package is a JSON manifest with a format name, schema version, minimum app version, agents, and optional plans, signed with Ed25519. The publisher ID is the public key. The private key lives in the OS credential store.
- Only the role, name, title, look, and instructions of an agent are exported. Accounts, models, tools, memory, permission levels, and folders are not.
- Reading a package checks its size, digest, signature, schema, app version, and unknown fields, and refuses hidden characters and probable secrets. It is checked again at installation.
- Previewing never saves anything. Installation uses the digest that was previewed.
- Installed agents start confined, with no tools. Packaged plans wait for a person to start them.
- Versions only move forward, and history is kept. A remix gets its own signature and credits its source. An update changes only agents that came from the same publisher and package.

## Consequences

- A signature proves that a package is unchanged and which key made it, not who the person is. Clients show the publisher ID to compare with the sender.
- The catalog is local. A hosted registry needs the future shared service.
- Installation is several transactions. A crash part-way can leave some agents without the plans; installing again completes it.

## Alternatives considered

- **Reuse the agent template export:** rejected because it is unsigned and covers one agent.
- **Trust on first use without a preview:** rejected because instructions are untrusted input.
