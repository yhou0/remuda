# Remuda

> **Fresh horses for your agents.**

Remuda is a self-hosted worker fleet for AI agents and automation. It turns your own
Mac mini hosts—and, later, Linux machines—into clean, capability-matched environments
that are leased per task and returned to the herd when work is done.

This repository is at the **v0.1 pre-release stage**. It now runs a host-local Unix
socket daemon with a durable session store, a usable CLI, and a conservative Tart
provider. It is not production-ready yet: durable exec, artifact streaming, credential
injection, startup leases, and an external security review remain ahead.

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
| Lifecycle | Explicit state machine, atomic durable file store, restart reconciliation, idempotent stop/destroy | Startup lease, janitor execution |
| Providers | Stateful `mock` provider and Tart clone/run/stop/delete adapter | Docker, EC2, Firecracker |
| Clients | Remuda CLI with Hello-first v2 UDS operations: hello, doctor, inspect, start, raw framed attach, stop, and descriptor-safe workspace list/stat/read; the daemon and CLI keep workload bytes opaque | SSH UDS forwarding, arbitrary exec, full MCP tools |
| Safety | Typed failures, pinned images, provider-authoritative guest cwd, session-bound workspace authority, owner-only state files, SHA-256 attach-token verifiers, and a bounded/redacted Mock bootstrap-delivery seam | Artifact streaming and physical bootstrap credential injection |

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

## Run a local fleet

Requirements: Rust 1.85 or newer. The mock provider needs no external service; it is
useful for integration tests and for learning the API. Start the daemon in one terminal:

```sh
git clone https://github.com/yhou0/remuda.git
cd remuda
cargo test --workspace
cargo run -p remudad -- serve --provider mock \
  --state-dir .remuda-demo --socket .remuda-demo/remudad.sock
```

Then, from another terminal, drive the full lease lifecycle:

```sh
cargo run -p remuda -- --socket .remuda-demo/remudad.sock hello
cargo run -p remuda -- --socket .remuda-demo/remudad.sock doctor
cargo run -p remuda -- --socket .remuda-demo/remudad.sock start \
  --attempt-id att-demo --idempotency-key idem-demo \
  --image ghcr.io/example/remuda-macos@sha256:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa \
  --capability os=darwin --capability xcode=16.4 --capability simulator=ios-18 \
  --workspace-root "$(pwd)"
cargo run -p remuda -- --socket .remuda-demo/remudad.sock ps
cargo run -p remuda -- --socket .remuda-demo/remudad.sock attach SESSION_ID \
  --attempt-id att-demo --attach-token-file /secure/path/attach-token < input.bin > output.bin
cargo run -p remuda -- --socket .remuda-demo/remudad.sock workspace-list SESSION_ID crates --limit 100
cargo run -p remuda -- --socket .remuda-demo/remudad.sock workspace-stat SESSION_ID Cargo.toml
cargo run -p remuda -- --socket .remuda-demo/remudad.sock workspace-read SESSION_ID Cargo.toml --offset 0 --byte-limit 4096
cargo run -p remuda -- --socket .remuda-demo/remudad.sock stop SESSION_ID
```

The v2 daemon connection begins with Hello and then carries one bounded control
operation; the legacy v0.1 connection carries one bounded request. A session may opt
into one existing absolute host workspace root. Each list, stat, or read operation
reopens that durable authority with descriptor-relative no-follow traversal; it rejects
traversal and every symlink, and cleanup never deletes the root. Reads return opaque
bytes as base64 and are capped at 128 KiB so the response remains inside the 256 KiB
v2 control-frame bound. A v2 response with `ok: false` is still printed as structured
JSON, but the CLI exits non-zero so automation cannot mistake a typed daemon error for
success.

The daemon persists each state change by writing `sessions.v5.tmp`, syncing it, and
atomically renaming it to `sessions.v5`. On first open it migrates `sessions.v1` through
`sessions.v4` without deleting the source file. The v5 format persists a non-secret SHA-256
attach-token verifier plus only bootstrap `id`, expiry, guest target, and redacted delivery
status—never the raw bearer token or bootstrap bytes. The v2 migration preserves the
no-workspace idempotency fingerprint. On restart it compares durable state with the provider's
resource list before it admits new work.

### Use a Tart host

On a macOS host with [Tart](https://tart.run/) installed and an approved digest-pinned
image, switch `--provider` to `tart`:

```sh
cargo run -p remudad -- doctor --provider tart
cargo run -p remudad -- serve --provider tart \
  --xcode 16.4 --simulator ios-18 \
  --attach-idle-timeout-ms 0 \
  --tart-command-timeout-ms 60000 --tart-output-limit-bytes 16384 \
  --state-dir .remuda --socket .remuda/remudad.sock
```

For every accepted lease, the adapter directly invokes `tart clone IMAGE remuda-SESSION`,
starts it with `tart run --no-graphics`, and later uses `tart stop` plus `tart delete`.
It never interpolates image references into a shell. Finite Tart commands run in their own
process group, have a configurable 100–300,000 ms timeout, and retain at most 1 KiB–1 MiB
from each output stream; a timed-out command terminates its complete process group. The image
recipe must establish the configured guest working directory (default: `/Users/admin/remuda`).

The Tart adapter has local fake-executable coverage; its physical VM lifecycle has not yet
passed the dedicated-host gate. Executing arbitrary commands inside the guest is not implemented
yet, so this release should not be positioned as an agent sandbox service.

`AttachSession` transport idle timeouts are disabled by default (`--attach-idle-timeout-ms 0`),
so a healthy silent workload is governed by the caller's cancellation or heartbeat policy. An
operator may set a bounded value from 100 to 3,600,000 milliseconds when a local safety policy
requires it; this does not replace Symphony's turn or stall timeout semantics. The CLI reads the
bearer credential from a caller-owned token file (`--attach-token-file`) so the raw token is not
placed in the process argv; the caller should protect that file with owner-only permissions.

## Repository layout

```text
crates/
  remuda-core/  protocol-neutral domain model and provider contract
  remuda-wire/  bounded, dependency-free UDS request/response protocol
  remudad/      daemon, atomic store, mock and Tart providers, UDS server
  remuda/       thin UDS CLI
docs/           architecture decisions and contributor-facing design notes
```

## Roadmap

- **v0.1:** Durable exec, artifact streaming, credential-file injection, startup leases,
  and CLI/MCP operations over SSH-forwardable UDS.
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
