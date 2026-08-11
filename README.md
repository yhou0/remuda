# Remuda

> **Fresh horses for your agents.**

Remuda is a reliable host-local session runtime and toolkit for AI agents and automation.
It turns one caller-selected Mac host into clean, capability-matched environments that are
leased per task and reclaimed when work is done. The runtime is exposed through a durable
daemon, a thin CLI, and a versioned local protocol; callers may compose multiple hosts into
a fleet, while Remuda itself does not yet provide host selection or a central scheduler.

This repository is at the **v0.1 pre-release stage**. It now runs a host-local Unix
socket daemon with a durable session store, a low-level CLI, and a conservative Tart
provider. Treat it as a narrow runtime toolkit, not a general agent sandbox service: the
Mock provider simulates lifecycle behavior, while a declared physical Tart workload and
guest-side result have not passed their release gate yet.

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

For command discovery, run `cargo run -p remuda -- --help` or
`cargo run -p remuda -- help start`. The CLI help names the supported lifecycle and keeps
the Mock simulation, physical Tart path, and experimental MCP entrypoint distinct.

## Run the public-boundary Mock quickstart

The quickstart exercises the real framed Unix-socket boundary without requiring Tart or a
second terminal. It generates its own attempt identity, starts one temporary Mock daemon,
attaches twice to the same opaque echo workload, reads a session-bound workspace, stops the
session, and removes its temporary state:

```sh
cargo run -p remudad --example quickstart
```

This proves protocol and lifecycle behavior only. The workspace file is a pre-seeded host
fixture; a real guest workload writing back through a physical Tart mount remains a separate
release gate.

## How others use Remuda

Remuda is installed on the Mac that owns the workload; it is not currently a hosted URL or a
shared worker service. Rust users can build both binaries with:

```sh
cargo install --path crates/remuda --locked
cargo install --path crates/remudad --locked
```

Tagged preview builds are published as architecture-specific macOS archives with SHA-256 checksums
through the [GitHub Releases workflow](.github/workflows/release.yml). The archive contains the
thin `remuda` client and the `remudad` host-local daemon, but it does not yet install Tart, a VM
image, a launchd service, or an Apple-signed/notarized installer. A second operator needs their own
Mac, Tart, approved image digest, disk headroom, and caller policy; SSH forwarding and a central
scheduler remain deferred. See [installation](docs/installation.md) for the exact paths and the
honest boundary between the Mock demo and the physical provider.

The intended integration boundary for a non-Rust caller is the versioned Unix-socket protocol.
Attacca/Symphony, for example, keeps its Elixir control plane and uses a thin adapter to map its
attempt, retry, attach, and cleanup semantics onto Remuda. It does not embed the daemon or depend
on private Rust modules. A separate stable Rust SDK is deliberately deferred until a real Rust
consumer proves that the CLI and protocol client are insufficient.

## Current scope

The initial workspace implements and tests the foundation below:

| Area | Included now | Deliberately deferred |
| --- | --- | --- |
| Admission | Exact capability matching, pinned-image validation, host-local capacity checks | Fleet-wide scheduler and control plane |
| Lifecycle | Explicit state machine, atomic durable file store, restart reconciliation, idempotent stop/destroy | Startup lease, janitor execution |
| Providers | Stateful `mock` provider and Tart clone/run/stop/delete adapter | Docker, EC2, Firecracker |
| Clients | Remuda CLI with Hello-first v2 UDS operations: hello, doctor, inspect, start, raw framed attach, stop, and descriptor-safe workspace list/stat/read; the daemon and CLI keep workload bytes opaque | Attacca/Symphony adapter, SSH UDS forwarding, arbitrary exec, full MCP tools |
| Safety | Typed failures, pinned images, provider-authoritative guest cwd, session-bound workspace authority, owner-only state files, SHA-256 attach-token verifiers, and a bounded/redacted Mock bootstrap-delivery seam | Artifact streaming and physical bootstrap credential injection |

The status table is a contract with contributors: scaffolding is never presented as a
working VM fleet.

## Architecture

```text
agent / CI / CLI / Attacca adapter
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

Read the fuller rationale in [docs/architecture.md](docs/architecture.md) and the packaging and
integration decision in [ADR 0002](docs/adr/0002-one-repo-runtime-toolkit-and-attacca-boundary.md).
The current external-consumer work is documented in the
[Symphony runnerd gap analysis](docs/symphony-runnerd-gap-analysis.md), the staged
[Attacca integration plan](docs/attacca-integration-plan.md), and the
[open-source adoption plan](docs/open-source-adoption-plan.md). The organized
[v0.2 implementation plan set](docs/plans/remuda-v0.2/README.md) contains the step-by-step work
breakdown, component plans, complete test catalog, and requirements traceability for implementation.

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

The daemon persists each state change by writing `sessions.v6.tmp`, syncing it, and
atomically renaming it to `sessions.v6`. On first open it migrates `sessions.v1` through
`sessions.v5` without deleting the source file. The v6 format persists a non-secret SHA-256
attach-token verifier, redacted bootstrap metadata, and bounded non-secret durable launch facts;
it never writes the raw bearer token, bootstrap bytes, or a shell command string. The v2 migration preserves the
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
starts it with `tart run --no-graphics` (adding `--dir HOST_ROOT` for a declared workspace),
and later uses `tart stop` plus `tart delete`.
It never interpolates image references into a shell. Finite Tart commands run in their own
process group, have a configurable 100–300,000 ms timeout, and retain at most 1 KiB–1 MiB
from each output stream; a timed-out command terminates its complete process group. The image
recipe must establish the configured guest working directory (default: `/Users/admin/remuda`).

The Tart adapter has both local fake-executable coverage and a dated physical vertical-slice
receipt covering clone, guest-agent readiness, opaque attach/reconnect, host-mounted workspace
read, and stop/delete. The physical receipt is intentionally narrower than a production workload
claim: the current stream bridge uses `/bin/cat`, and arbitrary guest command execution, bootstrap
delivery, capacity-one reuse, and restart recovery are not implemented yet. Do not position this
release as a general agent sandbox service. See the [physical vertical-slice receipt](docs/evaluation-receipts/2026-08-05-phase2a-tart-physical-vertical-slice.md)
for the exact digest, host limits, evidence, and cleanup boundary.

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
  limitations.md current supported surface and explicit release blockers
```

## Roadmap

The next gates prioritize a useful single-host experience over surface-area growth:

1. A truthful ten-minute Mock demo with discoverable CLI help and deterministic cleanup.
2. Repair the physical workload contract with a private launch descriptor, durable workload state,
   and a guest-resident reconnectable relay; then prove exact readiness, workspace writeback,
   bootstrap secrecy, daemon restart, and capacity-one reuse.
3. Installable macOS preview artifacts, service lifecycle, configuration, diagnostics,
   upgrade, rollback, and uninstall.
4. A language-neutral compatibility corpus followed by a disabled-by-default Attacca adapter and a
   bounded physical consumer canary; then close the remaining v0.2 security and fault-injection
   release gates.

A second provider, central scheduler, general MCP server, broad SDK family, and repository
split remain deferred until that path is independently repeatable and a real second consumer
justifies them. See
[the product scope and implementation roadmap](docs/product-scope-and-roadmap.md) for the
evidence gates and current checkpoint, and [current limitations](docs/limitations.md) for
the exact supported surface. The [adoption plan](docs/open-source-adoption-plan.md) describes the
path from a credible physical core to an installable, integrator-friendly project; a roadmap is not
a compatibility promise.

## Contributing and security

Small, contract-focused pull requests are welcome. Please read
[CONTRIBUTING.md](CONTRIBUTING.md), [CODE_OF_CONDUCT.md](CODE_OF_CONDUCT.md), and
[SECURITY.md](SECURITY.md) before opening an issue or pull request.

## License

Copyright 2026 the Remuda contributors.

Licensed under [Apache-2.0](LICENSE).
