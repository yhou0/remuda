# Remuda

> **Fresh horses for your agents.**

Remuda is a self-hosted worker fleet for AI agents and automation. It turns your own
Mac mini hosts—and, later, Linux machines—into clean, capability-matched environments
that are leased per task and returned to the herd when work is done.

This repository is at the **v0.1 foundation stage**. It is intentionally useful as a
well-tested domain contract today, but it does **not** yet launch Tart VMs or expose a
network daemon. Do not use it for production workloads yet.

## Why Remuda?

Agent work needs a different shape of worker than a long-lived build machine:

- An iOS task must get macOS and the right Xcode version—not a silent Linux fallback.
- A session may outlive the client that started it, then need to be reattached.
- Artifacts and credentials need deliberate boundaries instead of an ad hoc shared disk.
- A host restart must reconcile the durable session record with provider reality.

Remuda makes those constraints first-class. The flagship provider is Tart on macOS;
the provider contract also leaves room for Docker, EC2, and Firecracker without making
them a v0.1 promise.

## What becomes simpler

The hard part is not starting a VM. It is keeping several imperfect views of reality
from turning into duplicate work, leaked capacity, or an agent waiting forever.

| Production-shaped situation | A naive worker wrapper | Remuda's contract | Benefit |
| --- | --- | --- | --- |
| An iOS job asks for Xcode 15.4, but the host only has 16.4 | Starts on the nearest host and fails later | Rejects as `CapabilityUnsatisfiable` before provider side effects | No wrong-platform execution or wasted VM startup |
| Two macOS VMs already occupy a host | Clones first, discovers pressure later | Returns `CapacityBusy` from the single admission owner | Respects scarce Mac capacity and lets the caller park/retry |
| `remudad` dies while two VMs keep running | Forgets them or creates replacements | Rehydrates durable sessions and compares them with provider `list()` | No duplicate agents and no orphaned VM fleet |
| A VM disappears outside the daemon | Keeps reporting `running` from stale state | Marks the durable attempt failed from provider evidence | The orchestrator gets a typed, actionable result instead of a blind wait |
| Cleanup is retried after a client disconnect | Double-deletes or leaks a slot | Stop/destroy is idempotent and terminal state returns capacity | Retries are safe; the next task can start immediately |

The daemon reports facts and typed failure classes; it does not hide policy inside a
generic retry loop. An agent orchestrator can fix author errors, park unsatisfied work,
and retry capacity pressure without spending all three cases from one retry budget.

## Run the incident-driven example

The mock provider is stateful enough to demonstrate failure behavior without Tart or a
Mac fleet:

```sh
cargo run -p remudad --example incident_driven
```

It walks through four connected events: an incompatible Xcode request, two-slot host
saturation, daemon restart plus external VM loss, and repeated cleanup followed by
capacity reuse. Representative output:

```text
SCENARIO 1 — fail closed before touching the provider
  requested Xcode 15.4: Some(CapabilityUnsatisfiable); provider creates: 0

SCENARIO 2 — enforce the Mac host's two-VM budget
  sessions: 2; third request: Some(CapacityBusy); provider creates: 2

SCENARIO 3 — restart and reconcile against provider reality
  clean restart: both live sessions were rehydrated; no duplicate VMs

SCENARIO 4 — idempotent cleanup returns scarce capacity
  cleanup retry: safe; replacement session … admitted immediately
```

## Current scope

The initial workspace implements and tests the foundation below:

| Area | Included now | Deliberately deferred |
| --- | --- | --- |
| Admission | Exact capability matching, pinned-image validation, host-local capacity checks | Fleet-wide scheduler and control plane |
| Lifecycle | Explicit session state machine, immutable attempt IDs, restart reconciliation, idempotent stop/destroy | Startup lease, durable SQLite adapter, janitor execution |
| Providers | Stable provider trait and stateful `mock` provider with fault injection | Tart implementation, Docker, EC2, Firecracker |
| Clients | `remuda` CLI and an MCP readiness handshake | UDS-over-SSH transport, lease/attach/exec commands |
| Safety | Typed failures, provider-authoritative guest cwd, no unsafe Rust | Artifact streaming and session credential injection |

The status table is a contract with contributors: scaffolding is never presented as a
working VM fleet.

## Architecture

```text
agent / CI / CLI / MCP client
             │
             ▼
   remuda (thin client, no scheduling state)
             │  UDS locally / SSH-forwarded UDS remotely (planned)
             ▼
remudad (one host-local admission and lifecycle owner)
             │
             ▼
 provider-tart (v0.1 target) ──► ephemeral macOS VM
 provider-mock (today)       ──► deterministic contract tests
```

Every `remudad` makes local admission decisions. A central `remuda server` is a future,
opt-in component—not a hidden dependency in the first release.

## Design commitments

1. **Fail closed.** Capabilities are exact requirements; missing facts never match.
2. **Pin the image.** Dispatch accepts a non-empty OCI `@sha256:` reference, never a
   mutable rollout tag.
3. **One lifecycle source of truth.** A durable session record drives cleanup; provider
   `list()` is reconciliation evidence, not a competing state machine.
4. **Typed failures.** The daemon reports author-actionable, transient infrastructure,
   capability-unsatisfiable, and capacity-busy outcomes. The caller owns retry policy.
5. **Design for interruption.** Provider events, `Draining`/`Evicted`/`Relocating`, and
   optional checkpoint APIs exist in the contract now, so preemptible providers do not
   force a breaking protocol later.

Read the fuller rationale in [docs/architecture.md](docs/architecture.md).

## Try the scaffold

Requirements: Rust 1.85 or newer. No VM provider, daemon, or database is needed to
build the current foundation.

```sh
git clone https://github.com/yhou0/remuda.git
cd remuda
cargo test --workspace
cargo run -p remudad -- doctor
cargo run -p remudad --example incident_driven
cargo run -p remuda -- mcp serve
```

Expected MCP output is a single JSON-RPC-style readiness notification. It is a protocol
smoke test, not an MCP implementation yet.

## Repository layout

```text
crates/
  remuda-core/  protocol-neutral domain model and provider contract
  remudad/      host-local admission/lifecycle owner and mock provider
  remuda/       CLI and MCP entrypoint
docs/           architecture decisions and contributor-facing design notes
```

## Roadmap

- **v0.1:** Tart provider, SQLite-backed session store, UDS transport, graceful stop,
  durable exec, artifact streaming, credential-file injection, and CLI/MCP operations.
- **v0.2:** Docker provider, credential broker, optional virtiofs workspace integration,
  and a GitHub Actions executor.
- **v0.3:** Opt-in control plane, fleet registry, and EC2 provider with preemption-aware
  semantics.

See the issue tracker for milestones; a roadmap is not a compatibility promise.

## Contributing and security

Small, contract-focused pull requests are welcome. Please read
[CONTRIBUTING.md](CONTRIBUTING.md), [CODE_OF_CONDUCT.md](CODE_OF_CONDUCT.md), and
[SECURITY.md](SECURITY.md) before opening an issue or pull request.

## License

Copyright 2026 the Remuda contributors.

Licensed under [Apache-2.0](LICENSE).
