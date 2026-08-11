# Current limitations

Remuda is a v0.1 pre-release host-local runtime toolkit. The project has strong local protocol and
lifecycle evidence, but it is not yet a production agent sandbox or a complete worker fleet.
This page is intentionally short and should be updated whenever a release gate changes.

## What is usable today

- The Mock provider runs deterministic capability, capacity, persistence, attach, reconnect,
  workspace-authority, bootstrap-redaction, and cleanup scenarios.
- `remudad --example quickstart` exercises the public v2 UDS boundary without Tart or a second
  terminal.
- The CLI can negotiate Hello, inspect and start sessions, bridge opaque attach bytes, read a
  declared host workspace, and stop sessions.
- A declared shell-free workload argument vector is validated at the wire boundary; fake Tart
  coverage verifies the exact guest readiness acknowledgement before workload bytes are exposed.
- The production Tart adapter has fake-executable coverage for argv construction, bounded
  commands, launch failure compensation, collision handling, external loss, and reconciliation.

## What is not yet a release guarantee

| Area | Current truth | Required before claiming it |
| --- | --- | --- |
| Physical Tart workload | A dated [L3 canary receipt](evaluation-receipts/2026-08-05-phase2a-tart-physical-vertical-slice.md) proves digest-pinned clone, guest-agent readiness, opaque attach/reconnect, host workspace read, and VM reclamation. The repository now defines and fake-tests the declared workload handshake, but the physical receipt still uses `/bin/cat`. | Two consecutive capacity-one runs with a declared workload, guest result, and current receipts. |
| Workload identity and restart | Fake Tart validates a hard-coded readiness identity, but a real workload has no pre-readiness identity source yet; normalized workload argv is provider memory and `tart exec -i` is not a restart-safe endpoint. | A private launch descriptor, durable workload migration, guest-resident single-workload relay, daemon-restart reattach, and duplicate-launch negatives. |
| Guest workspace | The public workspace API reads the declared host-mounted authority, and the physical run verified that boundary. Guest-side writeback and cleanup-preservation are not closed. | Physical guest mount/writeback, cleanup-preservation, and slot-reuse evidence. |
| Bootstrap secret | Mock accepts a bounded private seam and persists only redacted metadata. | Guest-only mode-0600 delivery, removal, and seeded-marker scans across host/process/log/image surfaces. |
| Installation | Source builds and `cargo run` are supported; a tag-triggered GitHub Release workflow now provides the preview packaging skeleton. Signed/notarized binaries, service templates, upgrade, rollback, and uninstall are not yet released. | Operator preview artifacts and lifecycle tests. |
| Scheduling | The caller selects a host and owns retries, host choice, work queues, and task state. | A separate, explicitly scoped control-plane project. |
| MCP | `remuda mcp serve` is a readiness-only compatibility stub. | A real lifecycle consumer and compatibility tests. |
| Exec and artifacts | One opaque workload stream and bounded workspace reads exist; arbitrary multi-command exec, artifact storage, and sync are deferred. | Separate security, quota, cancellation, and storage contracts. |
| Consumer integration | The current `symphony-runnerd` gap is documented; no Remuda adapter or L4 canary exists. | The [staged replacement plan](attacca-integration-plan.md), including response-loss, both daemon restarts, capacity wait, credential/cleanup ordering, and side-effected failover evidence. |
| Public SDK surface | The Rust workspace contains reusable `remuda-core` and `remuda-wire` modules, but no stable general-purpose Rust SDK or multi-language SDK family is promised. | A real second Rust consumer, a compatibility policy, and conformance tests over the public protocol. |
| Repository shape | Core, protocol, daemon, CLI, and release workflow intentionally remain in one repository. | Independent consumers, maintainers, release cadence, and compatibility tests before any split. |

## How to interpret test results

- A green Mock or fake-Tart test proves a protocol, state, or provider-boundary invariant only.
- A physical Tart guarantee requires a receipt naming the image digest, provider version, host
  class, limits, cleanup evidence, and test layer.
- Planned, gated, and simulated behavior must not be presented as production-ready behavior in
  release notes, examples, or integration documentation.

## Safe issue reports

When reporting a problem, include the Remuda commit, command, provider, protocol operation, typed
failure envelope, and whether the issue reproduces with Mock or only with Tart. Never include attach
tokens, bootstrap bytes, private hostnames, or complete credential paths.
