# Remuda product scope and implementation roadmap

Status: active implementation checkpoint and product-readiness challenge; v0.2 runtime boundary is
accepted, while physical release guarantees remain proposed

Date: 2026-08-11
Scope: a small, host-local execution daemon for starting, attaching to, inspecting, and reliably cleaning up one isolated workload session.

## Current implementation checkpoint

- Phase 1 Mock control-plane, v2 Hello-first protocol, durable `sessions.v5` migration,
  reconnecting `AttachSession`, workspace authority, and the redacted Mock bootstrap seam are
  implemented at the public daemon boundary. The workspace currently discovers 138 tests, including
  the public single-slot `capacity_busy` admission and Stop→reuse E2E, the short-lived Tart `run`
  failure compensation E2E, the explicit long-silence attach policy test, and a real `remuda attach`
  CLI subprocess E2E. The thin `remuda attach` command now exposes the authenticated raw stream
  without interpreting workload protocol bytes. The v0.2 workload argument contract and exact
  Tart guest readiness handshake are now covered at the wire/provider boundary. A timing-sensitive
  fake-Tart negative test was stabilized by separating its identity failure from an unnecessarily
  short general clone timeout; three consecutive full local runs now pass all 138 tests across 21
  suites. Clean CI evidence remains the final baseline gate. Physical image execution remains open.
- Phase 2A now has a successful narrow physical Tart receipt: a digest-pinned VM cloned and booted,
  guest-agent readiness was verified, opaque attach/reconnect carried bytes, the host-mounted
  workspace was read, and `StopSession` reclaimed the VM. The same run found and fixed two real
  provider defects: Tart table-row parsing and early attach acknowledgement before guest-agent
  readiness. A declared workload, bootstrap, capacity-one reuse, and restart matrix remain open.
- The active Attacca/Symphony baseline at `af99b8da` is materially more capable than the earlier
  upstream snapshot. Its current `symphony-runnerd` owns a JSON-line protocol, session lifecycle,
  workspace leases/export, guest broker and AuthBridge inputs, remote stdio proxying, protocol and
  binary identity, janitor/retention behavior, and physical deploy canaries. A direct protocol swap
  is therefore not credible. The evidence and staged replacement boundary are recorded in the
  [runnerd gap analysis](symphony-runnerd-gap-analysis.md) and
  [Attacca integration plan](attacca-integration-plan.md).
- The first Milestone A usability slice is now implemented: no-argument and `--help` invocations
  show a command map, `help COMMAND` gives focused usage, and the help text explicitly labels the
  legacy lease and readiness-only MCP entrypoint. The plan's equally simple example-wrapper option
  is now met by `remudad --example quickstart`; a CLI-integrated `remuda demo` and clean-checkout
  onboarding receipt remain optional follow-ups. The public-boundary quickstart covers generated
  identity, UDS Hello, start, attach/reconnect, workspace list/read, stop, and temporary state
  cleanup without Tart. The supported surface and explicit blockers are summarized in
  [docs/limitations.md](limitations.md).
- Immediate next slice: repair the declared-workload contract before another physical claim. A real
  workload currently has no defined source for the session/attempt identity it must acknowledge,
  because public argv and ordinary environment are intentionally excluded and bootstrap delivery
  happens after readiness. The normalized workload also lives only in the Tart provider's memory,
  and `tart exec -i` is not a daemon-restart-safe endpoint. Define a bounded provider-private launch
  descriptor, persist the workload contract, and add a guest-resident single-workload relay before
  running the physical capacity-one slice. In parallel, build only the language-neutral Attacca
  compatibility corpus; the production adapter waits for the same physical/restart gates. Keep the
  Mock path as a ten-minute evaluation experience and follow the separate
  [open-source adoption plan](open-source-adoption-plan.md).

The detailed implementation sequence, component plans, stable task IDs, comprehensive test catalog,
and requirements traceability live in the
[Remuda v0.2 implementation plan set](plans/remuda-v0.2/README.md). That plan set is the execution
index; this document remains the product boundary and milestone authority.

## Product shape decision

The product scope is intentionally narrower than a general platform SDK. Remuda is one repository
and one Cargo workspace containing three public-facing layers:

1. `remudad`: the production host-local lifecycle owner;
2. `remuda`: the reference CLI and protocol client;
3. the versioned framed Unix-socket protocol for cross-language consumers.

`remuda-core` and `remuda-wire` remain focused reusable Rust modules. They are not yet a broad
stable SDK family, and the project will not split them into separate repositories in v0.2. A typed
Rust client crate is only justified if a real Rust consumer demonstrates that the CLI and protocol
boundary are insufficient.

Attacca/Symphony is the first external consumer target. Its Elixir control plane remains the owner
of tracker state, dispatch, retry, host selection, continuation, and task outcome. Its adapter must
use the public protocol and must not embed `remudad` or depend on private Rust APIs. This keeps the
daemon's restart, capacity, attach, and cleanup guarantees intact while preserving Attacca's
existing authority boundaries.

Distribution follows the same scope: GitHub Releases provide the two macOS binaries and checksums;
source builds remain available; crates.io waits for a real supported Rust consumer and an explicit
API compatibility policy.

## Product-readiness challenge

The current work demonstrates unusually careful lifecycle and failure reasoning, but it is still
optimized for proving an implementation rather than helping a new user accomplish a job. Remuda
should describe itself as a **narrow runtime toolkit prototype** until a real Tart workload completes the
published lifecycle. Test count, protocol breadth, and design-document depth are valuable evidence;
none of them is a substitute for first-use success.

### What the repository currently makes difficult

| Observed reality | Why it limits an open-source project | Decision |
|---|---|---|
| The quickstart builds two binaries with `cargo run` and requires users to coordinate terminals, a socket, a long digest, attempt identity, idempotency identity, capabilities, and token handling. | The first success teaches internal protocol fields before it demonstrates user value. | Add one guided local demo command and a short manual equivalent; generate safe local identifiers and fixtures where they are not the lesson. |
| The Mock provider proves lifecycle behavior but does not run the declared workload; the physical Tart canary now proves transport and workspace reads but still uses `/bin/cat` rather than a declared workload. | The project has a truthful control-plane canary, but not yet a useful task result for a newcomer. | Keep Mock explicitly labeled as a simulator and make a guest-image workload plus workspace write the next product gate. |
| The declared workload must acknowledge session and attempt identity before bootstrap delivery, but neither public argv nor ordinary environment carries those values. Its normalized argv is also only provider memory. | The fake executable can hard-code an identity that a real image cannot discover, and daemon restart can change the attached workload. | Add a private pre-readiness launch descriptor, durable normalized workload state, and a guest-resident reconnectable single-workload relay before the next physical claim. |
| Installation, service management, upgrade, uninstall, troubleshooting, and release artifacts are deferred to the final phase. | These concerns will expose configuration and state-ownership problems too late. | Introduce an installable developer preview and service lifecycle tests before finishing the long-tail fault matrix. |
| The repository contains Rust modules, a daemon, a CLI, a protocol, and a release workflow while v0.2 deliberately owns one host and no scheduling. | New users may mistake implementation layers for separate products or expect a fleet control plane. | Present one runtime toolkit with three public surfaces—daemon, CLI, and protocol—and keep the Rust crates as implementation modules until a real consumer needs a stable SDK. |
| Progress is summarized primarily by test totals and protocol cases. | A rising test count can conceal that no external user outcome has become possible. | Track release gates by user journeys, elapsed onboarding time, cleanup evidence, and independently repeatable receipts. |
| The physical validation path depends on scarce disk, a large image, and a timeout-policy decision on one host. | The central product claim has a single-person, single-machine bottleneck. | Publish a minimal image contract, required free-space budget, cache policy, canary-host checklist, and repeatable tagged L3 command. |
| The CLI returns dense JSON and a one-line usage error, and `mcp serve` is only a readiness stub. | Discovery and recovery require reading source or design documents; the placeholder may also be mistaken for an integration. | Add structured help, actionable errors, human and JSON output modes, and keep MCP experimental and unadvertised until it executes a real lifecycle. |

### Product principles for the remaining work

1. **Optimize time to first trustworthy result.** A new contributor on a clean Mac should reach a
   successful Mock lifecycle in ten minutes and understand exactly what it did not prove.
2. **Complete one narrow vertical slice before widening the contract.** The first physical slice is
   one workload, one attach stream, one workspace result, and deterministic cleanup.
3. **Make safe behavior the easy behavior.** Defaults, generated local identities, redacted output,
   preflight checks, and cleanup commands should remove avoidable ceremony without weakening the
   protocol contract.
4. **Separate audience paths.** A curious evaluator needs a demo; an operator needs installation and
   recovery; an integrator needs a stable machine-readable contract; a contributor needs fixtures
   that do not require Tart.
5. **Keep claims executable.** Every README capability must link to a command, public test, or current
   receipt. Planned and simulated behavior must be visually distinct from physical evidence.
6. **Prefer boring operations.** One documented state directory, one configuration format, one
   service definition, explicit logs, and an idempotent uninstall/cleanup story matter more than a
   second provider or control plane.

## Outcome-oriented plan from this checkpoint

This sequence changes priority, not the safety bar. The guarantee ledger remains authoritative, and
no Mock result closes an L3 or L4 requirement. Each milestone ends in something an external person
can repeat, rather than only an internal module being complete.

The existing numbered phases below remain the engineering evidence decomposition. They are no
longer a strictly chronological product sequence: Milestone A pulls contributor experience out of
Phase 4, Milestone B closes the narrow Phase 2A/2B vertical slice, Milestone C brings operational
packaging forward, Milestone D performs Phase 3, and Milestone E closes the remaining Phase 2C and
Phase 4 release gates. This avoids postponing all usability feedback until after the architecture is
expensive to change.

### Milestone A — Honest, ten-minute evaluation path

Goal: a Rust developer with no Tart installation can understand the value and exercise the durable
lifecycle without reading protocol documents first.

Deliverables:

1. Add `remuda --help`, per-command help, shell-friendly errors, and stable `--output human|json`.
2. Add a guided `remuda demo` (or an equally simple example wrapper) that starts an isolated temporary
   Mock daemon, exercises start/inspect/reconnect/workspace/stop, prints what was simulated, and
   removes its own temporary state.
3. Split the README into a two-minute product explanation, a ten-minute Mock path, and a clearly gated
   Tart operator path. Include expected output and a "what this proves" block for each.
4. Add a current limitations page and use it as the source for release notes and issue templates.
5. Record a clean-checkout onboarding receipt from a second local user or an automated pristine
   environment.

Acceptance gates:

- The Mock journey requires no hand-authored digest, session ID, token file, or second terminal.
- A failure names the failed phase, one likely cause, and the next diagnostic command.
- The demo leaves no daemon, socket, state directory, or capacity record behind.
- Documentation never implies that Mock executed a VM workload.

### Milestone B — Smallest useful physical Tart slice

Goal: prove the product thesis before expanding janitor, scheduler, provider, MCP, or control-plane
scope.

Deliverables:

1. Define and publish a minimal versioned guest-image contract containing a private pre-readiness
   launch descriptor, one single-workload relay, attach transport, bootstrap target, and host-mounted
   workspace expectations.
2. Make `doctor` validate Tart version, architecture, image availability, free-space headroom,
   configured capacity, state/socket permissions, and the workload transport without changing state.
3. Persist the normalized workload and launch identity, then implement one declared workload through
   physical guest readiness and exact identity acknowledgement without public argv/environment
   identity injection.
4. Complete attach, disconnect/reconnect, host-to-guest and guest-to-host workspace visibility, and
   stop/delete with capacity-one reuse.
5. Provide a tiny echo or JSON-RPC fixture whose successful result is visible in the authoritative
   workspace and whose failure modes are deterministic.

Acceptance gates:

- A clean supported Mac follows public documentation from install to result and cleanup.
- Two consecutive runs on the same release candidate leave zero VM, child process, secret marker,
  socket, or occupied capacity slot.
- Wrong identity, early workload exit, and client disconnect produce typed outcomes without a false
  ready state.
- A daemon restart reattaches to the same guest workload; it never falls back to `/bin/cat` or starts
  a second workload for the same attempt.
- The L3 receipt records image digest, Tart version, free-space budget, elapsed startup time, and
  workspace-preservation evidence.

### Milestone C — Operator-grade preview

Goal: make repeated use safe without requiring repository knowledge.

Deliverables:

1. Publish versioned binaries plus checksums and a macOS `launchd` service template; keep source builds
   supported but no longer mandatory for evaluation.
2. Add one documented configuration file with `check-config`, explicit precedence, safe defaults, and
   redacted effective-configuration output.
3. Add `status`, `logs` guidance, drain, and explicit orphan inspection/cleanup. Destructive cleanup
   must show exact targets and support a dry run.
4. Test install, restart, upgrade, rollback, and uninstall while preserving or intentionally migrating
   durable state.
5. Publish a troubleshooting decision tree based on typed failures and `doctor` evidence.

Acceptance gates:

- An operator can identify provider, state, capacity, and cleanup health without opening the state
  file or reading source.
- Upgrade and rollback are rehearsed against the previous preview artifact.
- Uninstall explains what remains, removes only Remuda-owned resources, and is idempotent.

### Milestone D — Integrator contract and real consumer

Goal: prove that Remuda removes reliability work for a caller instead of moving complexity into an
undocumented adapter.

Deliverables:

1. Publish the language-neutral compatibility corpus, exact attempt lookup/replay rules, typed
   failure mapping, and process-level conformance driver. Do not introduce a general SDK from
   abstraction alone.
2. Build the disabled-by-default Attacca adapter outside the daemon authority boundary, reusing
   Attacca's current host selection, SSH tunnel, workspace placement, broker, and result owners.
3. Exercise response loss, caller and daemon restart, guest-relay reattach, capacity wait,
   cancellation, terminal cleanup ordering, credential revocation, and new-attempt failover after
   side effects.
4. Run one zero-token physical fixture and one real long-lived agent canary twice from the public
   consumer boundary, following the [bounded rollout plan](attacca-integration-plan.md).

Acceptance gates:

- The adapter contains no hidden host fallback, duplicate retry owner, or workspace deletion shortcut.
- A caller restart recovers or explicitly stops the existing immutable attempt before dispatching
  another.
- Existing runnerd attempts retain their original owner; no live attempt migrates between daemons,
  and rollback affects new dispatch only.
- An integrator can distinguish author error, unsatisfied capability, busy capacity, transient
  infrastructure, and terminal workload failure without parsing log text.

### Milestone E — v0.2 open-source release candidate

Goal: earn a stable preview label through independent repeatability and maintainability.

Deliverables:

1. Close the remaining guarantee-ledger and fault-injection rows required by the completed vertical
   slice, including bootstrap secrecy, reconciliation, janitor, disk admission, and workspace
   preservation.
2. Run security review, dependency/license audit, malformed-input tests, seeded-secret scans, and the
   full L0–L4 release matrix.
3. Add issue and pull-request templates, support boundaries, compatibility policy, changelog, release
   process, and at least three `good first issue` tasks backed by Mock fixtures.
4. Ask an external evaluator to complete install, Mock demo, physical quickstart where hardware is
   available, failure diagnosis, and uninstall using only public artifacts.

Acceptance gates:

- Zero README claims depend only on an unexecuted plan.
- All required physical tests link to current receipts; no ignored test silently counts as green.
- Median clean-machine Mock onboarding is at most ten minutes, and the documented physical path is at
  most thirty minutes after the pinned image is locally available.
- The release has a named maintainer response policy and a documented compatibility window.

### Explicit deferrals until Milestone E is green

- a second production provider;
- central host registry, scheduler, or web UI;
- dynamic provider plugins;
- arbitrary multi-command exec;
- general MCP server, broad SDK family, or separate repository;
- artifact service, workspace synchronization, snapshotting, or checkpointing;
- performance optimization not tied to measured startup, attach, or cleanup budgets.

These are attractive expansion paths, but each would multiply support and security surface before
the single-host Tart experience has demonstrated repeatable user value.

## Executive decision

Remuda v0.2 will be a **host-local isolated-session runtime toolkit**, not a fleet scheduler, CI
system, cloud control plane, credential broker, image builder, or general remote-shell service.

The toolkit has one repository, one daemon owner, one reference CLI, and one versioned local
protocol. This is a product boundary decision, not a promise that every internal crate is already
a stable public library.

The release has one production provider, Tart, and one primary outcome:

> A caller can select an existing Mac host, request a capability-compatible macOS VM, start one long-lived process, attach to its byte stream, read its authoritative workspace, survive daemon restart, and cleanly reclaim the VM.

Future Firecracker, container, GitHub Actions Runner, and externally provisioned Spot-host support may reuse the protocol. They do not belong in v0.2.

## Product thesis

Virtualization tools create machines. Orchestrators decide what work should run. Remuda owns the narrow reliability gap between them:

```text
caller-selected host
        │ local UDS or caller-owned tunnel
        ▼
     remudad
        │ admission + lifecycle + reconciliation
        ▼
 isolation provider
        │
        ▼
 one workload process + one authoritative workspace
```

The product is valuable when a workload lasts longer than one shell command, may need reattachment,
carries bounded session authority, and must not leak capacity or workspace state after interruption.
The CLI makes that boundary discoverable, the daemon owns it, and the protocol makes it usable from
Attacca and other languages.

## User guarantee

Positive guarantee:

- An accepted request creates at most one isolated environment for one immutable attempt.
- The requested operating system, architecture, toolchain, isolation, and image requirements match exactly before provider side effects.
- A session becomes ready only after the guest and workload transport prove the exact session identity.
- The caller can reconnect to the workload stream and read the declared authoritative workspace.
- Stop, retry, client disconnect, daemon restart, and external VM loss converge to an observable terminal result.

Negative guarantee:

- No silent platform or toolchain fallback.
- No mutable image reference.
- No successful start response for a dead or unverified attach transport.
- No local-filesystem fallback when the workspace is remote.
- No session secret in argv, ordinary environment variables, logs, provider state, or the reusable image.
- No automatic retry, host selection, business-state transition, or cloud provisioning hidden inside the daemon.

## Guarantee-driven implementation rule

Every implementation slice starts from an externally observable guarantee, not a module or function list. No slice is complete because its unit tests pass or because its code path was manually exercised once.

Before implementation, each slice must record:

1. the positive user-visible guarantee;
2. the negative guarantee—the behavior that must never occur;
3. the authoritative state owner;
4. the production entrypoint that consumes the behavior;
5. at least one successful end-to-end scenario;
6. at least one negative or failure end-to-end scenario;
7. required restart, concurrency, timeout, cleanup, and security cases;
8. the evidence artifact that will prove the slice is safe to continue from.

The implementation sequence for every slice is mandatory:

```text
guarantee and acceptance criteria
        ↓
failing executable test through the real public boundary
        ↓
smallest implementation that makes the focused test pass
        ↓
negative, restart, race, quota, and cleanup scenarios
        ↓
broader conformance and regression suites
        ↓
physical-provider E2E when provider behavior is affected
        ↓
recorded evaluation receipt and next-slice decision
```

Rules:

- Every behavioral acceptance criterion maps to a test before implementation begins.
- Tests must use the real daemon/public protocol boundary whenever the behavior is observable there.
- Provider command planning may use unit tests, but provider lifecycle claims require an end-to-end provider test.
- A mock-only result can validate protocol and state behavior; it cannot validate a physical Tart guarantee.
- A physical test may be tagged and run on dedicated hardware rather than on every commit, but the affected slice cannot be called complete until that test passes.
- Fault injection must target boundaries, not private implementation details: process exit, socket closure, malformed frame, delayed readiness, stale state, external VM loss, disk pressure, timeout, and client disconnect.
- Test fixtures must prove that the guard has teeth by demonstrating the pre-implementation failure or an equivalent controlled negative.
- Evidence must identify the tested build, protocol version, provider/image identity, scenario, timestamps, result, and cleanup outcome.

## Evaluation layers

| Layer | What it evaluates | Required execution surface |
|---|---|---|
| L0 — pure contract | Capability matching, validation, transitions, error classification, redaction, path rules. | Library tests and deterministic/property-style cases. |
| L1 — daemon E2E | Protocol framing, session persistence, reconnect, idempotency, workspace API, stop, restart. | Real `remudad` subprocess over a temporary UDS and the public client. |
| L2 — provider-boundary E2E | Command argv, timeouts, readiness, attach acknowledgement, compensation, reconciliation. | Production provider adapter with controllable fake executables and guest fixtures. |
| L3 — physical Tart E2E | Real clone, boot, mount, guest transport, workload stream, stop/delete, host resource behavior. | Dedicated physical Mac host and digest-pinned image. |
| L4 — consumer E2E | A real external workload completes, reconnects, exposes workspace results, and rolls back safely. | Public API used by an external client with no private test shortcuts. |

Each phase below states which layers are required. Advancing to a later phase requires all earlier applicable layers to remain green.

## Scope boundary

| Remuda v0.2 owns | The caller or external system owns |
|---|---|
| Host-local capability and capacity admission | Selecting a host |
| Tart VM create, readiness, stop, and delete | Establishing SSH/VPN/network reachability |
| Immutable attempt and session state | Work queue and scheduling policy |
| One workload process and attach stream | Interpreting the workload protocol |
| Host-mounted workspace boundary and read API | Repository checkout and business artifacts |
| Opaque bootstrap-secret delivery | Minting, refreshing, authorizing, and revoking credentials |
| Restart reconciliation and orphan cleanup | Retry budgets and task state transitions |
| Structured health and failure evidence | Web UI and operator workflow |

## v0.2 public operations

The native protocol exposes only these operations:

| Operation | Purpose | Key guarantee |
|---|---|---|
| `Hello` | Negotiate protocol version, limits, and capabilities. | Unsupported clients fail before session side effects. |
| `Doctor` | Inspect non-secret host, Tart, image, workspace, and capacity readiness. | Evidence is safe to log. |
| `StartSession` | Admit, provision, boot, start one command, and establish attach readiness. | One idempotency key creates at most one attempt. |
| `AttachSession` | Bridge a bounded duplex byte stream to the workload. | Exact session identity is producer-acknowledged before workload bytes. |
| `InspectSessions` | Read durable state, provider evidence, metrics, and failure phase. | Durable session state remains authoritative. |
| `StopSession` | Stop the process, destroy the VM, and release capacity. | Repeated calls are safe. |
| `ListWorkspace` | List entries below the declared root. | Traversal and root escape fail closed. |
| `StatWorkspace` | Read bounded metadata for one entry. | The response identifies the workspace authority. |
| `ReadWorkspace` | Read bounded file bytes. | No server-local fallback or unbounded response. |

There is no arbitrary multi-command `Exec` in v0.2. A session owns one configured workload process. A later version may add exec only after the attach, cancellation, quota, and audit semantics are proven.

## Session specification

The public request describes requirements rather than provider commands:

```rust
pub struct SessionSpec {
    pub attempt_id: AttemptId,
    pub idempotency_key: String,
    pub image: ImageSpec,
    pub required_capabilities: CapabilitySet,
    pub resources: ResourceLimits,
    pub workspace: HostMountedWorkspace,
    pub workload: WorkloadSpec,
    pub bootstrap: Option<BootstrapSecret>,
}
```

### Image identity

v0.2 accepts a digest-pinned OCI reference because that is the selected provider's native distribution format. The protocol models it as an immutable artifact rather than exposing clone commands:

```rust
pub struct ImageSpec {
    pub reference: String,
    pub digest: Sha256Digest,
}
```

A future backend may interpret an immutable image bundle differently without changing session lifecycle or attach behavior.

### Capability dimensions

Stable dimensions include:

```text
platform.os
platform.arch
toolchain.xcode
toolchain.simulator
isolation.kind
workspace.mode
transport.attach
capacity.max_sessions
```

Provider-specific facts must be namespaced and must not be required by ordinary clients unless they intentionally select that provider.

### Resource limits

v0.2 records and validates:

- virtual CPU count;
- memory size;
- optional disk budget;
- session startup timeout;
- attach frame/line limits;
- workspace read limit;
- maximum active sessions on the host.

Unsupported limits fail admission instead of being silently ignored.

## Lifecycle and readiness

The current coarse transition from provisioning directly to running is expanded:

```text
Accepted
   │
   ▼
Provisioning ───────────────► Failed
   │
   ▼
Booting ───────────────────► Failed
   │
   ▼
GuestReady ────────────────► Failed
   │
   ▼
Attaching ─────────────────► Failed
   │
   ▼
Attached
   │
   ▼
Running ───► Stopping ───► Destroyed
```

Rules:

- Capacity is reserved at `Accepted` and released only at a terminal state.
- `GuestReady` requires provider evidence, not elapsed time.
- `Attached` requires the returned identity to match the requested session and attempt.
- Cleanup compensation is defined from every non-terminal state.
- A client disconnect does not imply session destruction.
- Provider reality is reconciliation evidence, not a second lifecycle owner.
- Interruption-related states may remain reserved in the schema but are not advertised as implemented capabilities.

## Workspace contract

v0.2 supports exactly one mode: `host_mounted`.

- The operator supplies an existing absolute host workspace path.
- The provider mounts it into the guest at a provider-returned path.
- The durable session records both identities and the selected authority.
- Workspace APIs resolve paths below the host root using traversal-safe primitives.
- VM deletion never deletes the host workspace.
- Workspace writes happen through the workload process, not through the control protocol.
- File reads are bounded and return typed errors for directory, symlink-policy, size, encoding, and disappearance cases.

Guest-owned workspace, bidirectional sync, export/import, snapshots, and artifact storage are deferred.

## Bootstrap-secret contract

The caller may provide one opaque, bounded, short-lived bootstrap payload:

```rust
pub struct BootstrapSecret {
    pub id: String,
    pub expires_at_epoch_ms: u64,
    pub guest_path: AbsoluteGuestPath,
    pub bytes: SecretBytes,
}
```

Required behavior:

- Delivered after guest readiness through a private session channel.
- Written once with mode `0600` to a non-workspace path.
- Never serialized into the durable session store.
- Never included in debug output, error evidence, argv, or normal environment variables.
- Removed on normal stop and best-effort cleanup.
- Only id, expiry, target, and redacted delivery status may be observed.

Credential minting, refresh, provider policy, and revocation services remain external.

## Protocol and transport

### Native protocol

- Framed JSON over a local Unix domain socket.
- Explicit protocol and schema version.
- Maximum request, response, stream-frame, and workspace-read sizes.
- Stable typed error envelope containing operation, phase, failure class, retryability, causation id, and bounded evidence.
- Build artifact digest and capability list in `Hello` and `Doctor`.
- UDS file ownership and mode checked on startup.

### Remote access

Remuda does not implement SSH orchestration in v0.2. A caller may forward the UDS using its existing secure transport. The daemon remains unaware of remote usernames, host registries, VPNs, keys, tunnels, or reconnect policy.

### Attacca/Symphony consumer compatibility profile

Active comparison baseline: `vialytics/symphony` `vialytics-runtime` at `af99b8da` (2026-08-11).
Remuda remains an execution substrate; Attacca remains authoritative for tracker state, issue
claims, retry queues, host selection, continuation turns, credential issuance/revocation, and task
outcome. The earlier `openai/symphony` snapshot is useful history but is no longer sufficient as a
compatibility target.

The first supported consumer mapping must preserve these boundaries:

- A Symphony issue dispatch and retry attempt map deterministically to one Remuda `attempt_id` and
  idempotency key. Losing the StartSession response or restarting Symphony must first inspect or
  replay that identity; it must not create a second VM or workload process.
- The selected worker host is part of the effective attempt identity. `capacity_busy` means wait or
  requeue. There is no silent local fallback, and failover after workspace or workload side effects
  requires a new immutable attempt rather than transparent replay on another host.
- Symphony's remote `workspace.root` maps to the caller-declared host workspace authority. Remuda
  never removes that root. For terminal issues, the connector obtains terminal StopSession evidence
  before Symphony performs its own root-confined workspace cleanup.
- `AttachSession` transports opaque workload bytes. Remuda does not interpret or auto-answer Codex
  approval, tool-input, or user-input-required messages; that policy remains with Symphony and the
  targeted app-server protocol.
- Symphony defines turn and stall timeouts from agent-event inactivity. Remuda transport liveness
  must not impose a shorter semantic idle limit: a healthy, silent long-running command remains
  attached until caller policy, explicit cancellation, peer loss, or a negotiated heartbeat says
  otherwise.
- Symphony currently does not restore live scheduler sessions after restart, while Remuda does
  persist provider-backed sessions. A connector restart therefore reconciles InspectSessions
  before fresh dispatch and must explicitly reattach or stop an existing matching attempt.
- Existing `symphony-runnerd` also supplies workspace leases/export, guest broker/AuthBridge
  coordinates, a remote stdio proxy, protocol/build identity, retention/janitor behavior, and
  physical deployment canaries. The first Remuda canary replaces only the host-mounted Tart profile;
  every other capability is explicitly adapter-owned or deferred in the gap analysis.

This profile does not add Symphony, tracker polling, SSH host pools, or retry scheduling to
`remudad`. It defines the L4 consumer contract for a future thin adapter. See the
[gap analysis](symphony-runnerd-gap-analysis.md) and the
[implementation plan](attacca-integration-plan.md) for the replacement sequence.

## Sources of truth

| Fact | Authority |
|---|---|
| Requested attempt and desired lifecycle | Remuda durable session record |
| Provider resource existence and health | Provider inspection evidence |
| Host capacity consumed by accepted sessions | Remuda admission owner |
| Workspace contents | Declared host-mounted workspace |
| Workload byte stream | Attached guest process |
| Credential authority | External issuer |
| Retry and task outcome | Caller |

No fact may be reconstructed through a fallback ladder when its authority is unavailable.

## Implementation structure

Keep the existing workspace small:

- `remuda-core`: protocol-neutral types, lifecycle, capability matching, typed failures.
- `remuda-wire`: framed protocol and bounded encoding/decoding.
- `remudad`: admission, durable state, Tart implementation, workspace reader, bootstrap delivery, reconciliation, janitor, UDS server.
- `remuda`: thin CLI and diagnostic client.

Do not extract provider plugins, a client SDK family, or a control-plane crate until a second real
consumer or production backend proves the need. Keep Attacca integration at the public protocol
boundary and in its own adapter.

## Delivery plan

### Phase 0 — Freeze the reduced contract (3–5 days)

Deliverables:

1. ADR recording the host-local scope, one-process model, host-mounted workspace, and non-goals.
2. Versioned protocol schema for the nine public operations.
3. State-transition table with compensation from every non-terminal state.
4. Threat model covering UDS access, argv construction, path traversal, bootstrap delivery, logs, and cleanup.
5. Acceptance-criteria ledger mapping every guarantee to L0–L4 tests.
6. Mock conformance scenarios and fault-injection matrix.
7. End-to-end harness that can launch a real daemon subprocess, connect through its UDS, capture structured evidence, and assert clean shutdown.

Required evaluation:

- Schema and transition tests demonstrate rejection of invalid states, unknown fields, oversized frames, mutable images, and unsafe paths.
- The empty daemon E2E harness proves it can detect startup failure, protocol incompatibility, unexpected exit, and leaked processes.
- Every later phase has named positive, negative, restart, race, cleanup, and physical scenarios before implementation starts.

Exit gate: every field has an owner, every operation has size/time limits, every acceptance criterion has an executable test destination, and the harness has demonstrated at least one intentional red failure.

### Phase 1 — Mock end-to-end session (1–2 weeks)

Deliverables:

1. Framed versioned protocol and `Hello` negotiation.
2. Expanded durable state machine and schema migration from the current session store.
3. Idempotent `StartSession`, attach-ready handshake, disconnect/reconnect, inspection, and stop.
4. Safe workspace list/stat/read implementation.
5. Bootstrap-secret redaction and in-memory delivery seam.
6. Fault injection at provision, boot, readiness, bootstrap, attach, stream, stop, destroy, save, and reconciliation boundaries.

Current mock-slice status: the framed protocol, durable migration, immutable start,
inspection, stop, descriptor-safe workspace list/stat/read, and a **mock-only** raw
`AttachSession` stream are implemented at L0/L1. The attach stream uses a CSPRNG-issued
256-bit bearer credential; only its SHA-256 verifier is persisted in `sessions.v5`, the raw
credential is emitted once in the successful initial `StartSession` response, and it is absent
from inspect and stop responses. Exact attempt acknowledgement precedes bridged bytes; a clean
zero-frame detach preserves `Running` for reconnect, while a malformed/oversized frame,
unexpected EOF, or acknowledgement mismatch converges through cleanup. Production attach
transport idle timeouts are disabled by default and can be explicitly bounded by the operator;
direct Mock timeout, early-provider-close, and wrong-producer fault cases are covered locally.
The workspace operation remains session-bound host authority only, not a
physical Tart mount. A Mock-only bootstrap seam now accepts a maximum 32 KiB base64 payload,
rejects it before admission if expired, retains its raw bytes only in daemon memory, and persists
only `id`, expiry, guest target, and `pending`/`delivered`/`removed` state in `sessions.v5`.
It delivers once after the provider's exact attach acknowledgement, fails closed on daemon restart
while delivery remains pending, and converges on delivery failure. This is not yet a physical
guest-only `0600` write: Mock readiness fault injection, Tart bootstrap transport, guest-file
removal, process/environment scans, and the complete fault matrix remain pending. The CLI now
exposes the raw authenticated AttachSession stream, but it does not add workload-protocol
interpretation or arbitrary exec. Restart reconciliation retains only safe `Booting`/`Running` records; it compensates an
impossible Accepted-side-effect record and incomplete provisioning/guest-ready/attach/drain/
relocation states to avoid stranded capacity. A `Stopping` record whose resource is already absent
becomes `Destroyed`, preserving successful cleanup evidence across the final crash point.
The current receipt includes a real daemon migration from a v1 fixture through reconciliation,
inspection, and idempotent terminal StopSession.

Required evaluation:

- **L0:** transition, validation, redaction, size-limit, and path-confinement suites.
- **L1:** real daemon/client flows for every public operation; one complete `start → attach → disconnect → reconnect → workspace read → stop` scenario.
- **L1 negative:** capability mismatch, capacity busy, duplicate idempotency key, wrong attach identity, malformed/oversized frame, unsafe workspace path, expired bootstrap, client loss, stop during every intermediate state, and daemon restart at every persisted transition.
- **L2:** controllable provider fixture proves argv boundaries, readiness acknowledgement, stream closure, timeout, and cleanup compensation without calling Tart.
- Store migration E2E starts from a real legacy file fixture and proves existing records remain inspectable and stoppable.
- A pre-fix/guard mutation or controlled negative demonstrates that duplicate-attempt, attach-identity, traversal, and redaction tests fail when their protection is removed.

Exit gate: the mock provider passes 100% of the public conformance suite through the real daemon boundary, all fault-injection cases converge without leaked process/socket/capacity state, and the evaluation receipt records exact test/build identities.

### Phase 2 — Tart production path (2–4 weeks)

Deliverables:

1. Bounded Tart command execution with safe argv, timeouts, captured bounded stderr, and compensation.
2. Clone, boot, guest readiness, host workspace mount, workload start, attach, stop, and delete.
3. Persistent provider resource identity and restart reconciliation.
4. Capacity and disk admission, active-lease protection, and orphan janitor.
5. Bootstrap-secret delivery to a guest-only `0600` file.
6. Structured doctor/smoke output and basic CPU, memory, disk, startup, and cleanup observations.

This phase is implemented as three independently gated slices.

#### Phase 2A — VM lifecycle

Guarantee: an admitted request creates at most one compatible VM and every failed create/boot path compensates safely.

Required evaluation:

- **L2:** production Tart adapter driven by a fake Tart executable covers exact argv, non-zero exit, stderr bound, timeout, partial clone, partial run, name collision, external deletion, and repeated cleanup.
- **L3:** physical `doctor`, clone, boot readiness, inspect, stop, delete, capacity-busy, and slot-reuse E2E at maximum capacity one.
- Restart the daemon after each durable lifecycle transition and verify no duplicate VM is created.

Current local status: the production adapter has a fake-executable L2 suite through the real
daemon and v2 UDS boundary. It covers direct argv, bounded stderr, finite-command timeout and
process-group termination, immediate and short-lived run failure with clone compensation,
clone-name collision without foreign deletion, external deletion, repeated stop, and reaping of the background
`tart run` wrapper, and restart reconciliation after external loss without a replacement clone.
The 2026-08-05 L3 receipt now establishes a successful public `StartSession` on a real Mac with a
fixed digest, guest-agent readiness, headless boot, real inventory parsing, opaque attach,
disconnect/reconnect, host-mounted workspace read, stop, and VM reclamation. The physical run also
proved fail-closed behavior when attach is attempted before guest readiness. It is deliberately
**not** a complete Phase 2 workload result: the provider still bridges `/bin/cat`, does not inject a
guest bootstrap file, and has not yet passed capacity-one reuse or restart on physical hardware.
See [the physical vertical-slice receipt](evaluation-receipts/2026-08-05-phase2a-tart-physical-vertical-slice.md)
for commands, evidence, and exact boundaries.

#### Phase 2B — Workload, attach, physical workspace mount, and bootstrap

Guarantee: readiness is reported only after the exact workload transport is attached; the caller reads the authoritative workspace; bootstrap bytes remain private.

Required evaluation:

- **L2:** controllable guest fixture exercises delayed readiness, wrong identity, early proxy exit, stream truncation, half-close, reconnect, workspace traversal, size limit, symlink policy, expired bootstrap, and delivery failure.
- **L3:** physical start and attach of an echo/JSON-RPC fixture; disconnect/reconnect; host-to-guest workspace visibility; guest-to-host file visibility; list/stat/read; forced attach failure; bootstrap delivery and removal.
- Scan host process argv/environment, daemon output, durable store, workspace, reusable image, and guest process listing for a seeded secret marker.

#### Phase 2C — Reconciliation, janitor, and resource evidence

Guarantee: restart, external loss, stale records, and cleanup retries converge without deleting an active workspace or leaking capacity.

Required evaluation:

- **L2:** deterministic stale-record, late-writer, janitor TTL, active-lease protection, disk admission, and provider-list failure scenarios.
- **L3:** daemon kill/restart with a running VM, external VM deletion, stop during boot/attach/run, cleanup retry, disk-pressure rejection, orphan TTL cleanup, and capacity reuse.
- Every destructive physical scenario verifies the host workspace remains intact.

Phase 2 exit gate: all three slice receipts are green. A physical-host suite proves start, ready, exact attach, workspace readback, bootstrap secrecy, restart reconciliation, idempotent stop, orphan cleanup, workspace preservation, and slot reuse at capacity one.

### Phase 3 — Real workload canary (1–2 weeks)

Deliverables:

1. Run one real long-lived agent process through the native API.
2. Verify reconnect without creating a second VM or process.
3. Exercise stop during provisioning, boot, bootstrap, attach, and running.
4. Exercise client loss, daemon restart, external VM deletion, disk pressure, and stale state.
5. Scan argv, environment, logs, store, workspace, and reusable image for bootstrap-secret leakage.
6. Rehearse rollback to the previous execution path without changing the workspace.
7. Run a Symphony-compatible consumer against the native API without moving tracker, claim, retry,
   approval, or host-selection authority into Remuda.

Required evaluation:

- **L4 happy path:** a real long-lived agent workload completes through the public API, produces a workspace result, disconnects/reconnects, and stops cleanly.
- **L4 negative path:** workload startup failure, workload crash, unresponsive stream, client loss, daemon restart, host connectivity loss, external VM loss, and cancellation each produce a typed, actionable result.
- **L4 recovery path:** reuse the same workspace after a failed attempt with a new immutable attempt id; prove no process, secret, VM, socket, or capacity slot from the prior attempt remains.
- **L4 rollback path:** switch back to the previous execution mechanism without copying, rewriting, or losing the authoritative workspace.
- **L4 Symphony compatibility:** response loss and orchestrator restart reconcile the same attempt;
  a live stream may remain silent beyond any operator-configured transport idle limit;
  `capacity_busy` waits
  without fallback; terminal cleanup stops the session before caller-owned workspace removal; and
  failover after side effects uses a new attempt identity.
- Repeat the full successful scenario twice consecutively on the exact release candidate build and image.

Exit gate: two consecutive clean canaries at capacity one, every negative scenario is evaluated, zero leaked authority, zero orphan VM, and a documented rollback completes within 15 minutes.

### Phase 4 — Open-source v0.2 hardening (1 week)

Deliverables:

1. macOS installation and service templates.
2. Minimal image recipe contract instead of a large general-purpose runner image.
3. Quickstart, operator runbook, troubleshooting guide, threat model, and compatibility policy.
4. Mock CI plus separately tagged physical-host tests.
5. Example client that starts a generic echo or JSON-RPC workload without depending on a particular orchestrator.
6. Security review of protocol parsing, command construction, UDS permissions, workspace traversal, bootstrap delivery, and cleanup.

Required evaluation:

- A clean-machine onboarding test follows only the public documentation and records every command/result.
- The example client passes L1 and L4 happy/negative scenarios without private fixtures.
- Package/install/uninstall/upgrade tests prove service ownership, UDS permissions, state preservation, and safe rollback.
- Compatibility tests use the released protocol schema and reject unsupported major versions.
- Security tests rerun seeded-secret scans, path attacks, malformed frames, oversized inputs, and command-argument injection attempts.
- The complete L0–L4 matrix runs against the release candidate; ignored physical tests require a linked, current physical receipt rather than being silently skipped.

Exit gate: a new host can be onboarded from public documentation, the example completes the full session lifecycle, every guarantee has current evaluation evidence, and no required test is represented only by a mock or unit assertion.

Indicative elapsed time: **6–10 weeks** for one focused engineer with reliable access to a physical canary host. This is not a delivery commitment: failing E2E evidence stops progression, and physical guarantees are never waived to preserve a date.

## First implementation backlog

Every backlog item includes its tests and cannot be split into “implementation now, E2E later”:

1. Write the reduced-scope ADR, guarantee ledger, and red acceptance scenarios.
2. Build the daemon-subprocess E2E harness and prove it catches an intentional startup/protocol failure.
3. Specify the bounded framed schema and first add compatibility, malformed-frame, unknown-field, and size-limit E2E tests.
4. Add `attempt_id`, idempotency key, limits, workspace, workload, and redacted bootstrap metadata after duplicate-attempt and persistence E2E tests are red.
5. Expand lifecycle states only after transition, crash-point, stop-during-state, and restart E2E scenarios exist.
6. Implement mock attach only after wrong-identity, early-close, reconnect, and byte-integrity E2E scenarios exist.
7. Implement workspace list/stat/read only after traversal, symlink, size, disappearance, and wrong-authority E2E scenarios exist. (The descriptor-safe mock L0/L1 slice is complete; physical mount coverage remains pending.)
8. Implement Tart command execution only after fake-executable argv, timeout, partial-side-effect, and compensation E2E scenarios exist.
9. Implement physical guest readiness and attach only after the private launch descriptor,
   restart-safe guest relay, durable workload migration, and tagged clone/boot/attach/forced-failure
   scenarios are runnable on the canary host.
10. Implement reconciliation and janitor only after stale-state, external-loss, active-lease, late-writer, TTL, workspace-preservation, and slot-reuse E2E scenarios exist.
11. Implement bootstrap delivery only after seeded-marker leakage scans and delivery/removal failure scenarios exist.
12. Close v0.2 only after capacity-one physical and real-workload E2E matrices, clean-machine onboarding, and rollback rehearsal all have current receipts.
13. Publish the compatibility corpus after the physical workload contract is executable; add the
    Attacca adapter only after restart/replay, long-silence, capacity wait, terminal cleanup ordering,
    credential revocation, and side-effected failover tests are red through the public API.

## Explicit non-goals

The following are outside v0.2:

- central fleet registry or scheduler;
- automatic host selection;
- cloud instance provisioning or price optimization;
- Firecracker, container, or EC2 provider implementation;
- GitHub Actions registration or workflow execution;
- general credential broker;
- arbitrary remote shell or multi-command exec;
- writable workspace API or synchronization;
- artifact store or upload service;
- snapshot, checkpoint, restore, or live migration;
- web UI, dashboard, or multi-tenant control plane;
- MCP server beyond a possible future thin client adapter;
- dynamic provider plugin loading;
- mutable image tags or nearest-capability matching.

## Future compatibility without current implementation

### Firecracker

The v0.2 design is acceptable only if a paper mapping can implement:

- provisioning with immutable kernel/rootfs artifacts;
- guest readiness and attach through a guest channel such as vsock;
- the same lifecycle and typed failures;
- the same workspace authority contract through a backend-specific mount or volume;
- the same bootstrap-secret guarantee.

No Firecracker code is required for v0.2.

### GitHub Actions Runner

The official runner may later be used as the one workload process inside a Remuda session. Remuda will not implement the GitHub job protocol, runner registration, or autoscaling controller.

### Externally provisioned Spot hosts

A future caller may create a Spot instance, install or start `remudad`, and provide its endpoint. Remuda may reserve interruption states and provider events, but v0.2 does not call cloud APIs or own host leases.

If future cloud provisioning is justified, it belongs in a separate capacity layer rather than the host-local daemon.

## Scope-control test

Before adding a feature, answer:

1. Does it improve the reliability of one existing session?
2. Is it independent of business scheduling and task state?
3. Can at least two plausible backends use the concept?
4. Is it required by a demonstrated workload rather than a hypothetical integration?

If fewer than three answers are yes, keep the feature outside the core and outside v0.2.

## Success metrics

| Metric | v0.2 target |
|---|---|
| Wrong-platform or wrong-toolchain starts | 0 |
| Duplicate environments for one attempt | 0 |
| Ready reported before attach proof | 0 |
| Orphan VM after cleanup window | 0 |
| Workspace reads outside declared root | 0 |
| Secret occurrences in argv/env/log/store/workspace/image scans | 0 |
| Capacity-one clean-canary streak | 2 consecutive runs |
| Rollback time | Under 15 minutes, rehearsed |
| Mock public-operation conformance | 100% |
| Unsupported/deferred capabilities advertised | 0 |
| Behavioral acceptance criteria mapped to executable tests before implementation | 100% |
| Required guarantees proven only by unit or mock tests | 0 |
| Required physical E2E scenarios with a current release-candidate receipt | 100% |
| Test guards demonstrated to fail under controlled negative/mutation | 100% of load-bearing guards |

## Principal risks and controls

| Risk | Control |
|---|---|
| Provider details leak into the public protocol | Requirements-only schema; provider commands stay private. |
| Start succeeds before the workload transport is usable | Producer-acknowledged attach identity gates readiness. |
| Durable state and provider state become competing authorities | Durable record owns lifecycle; provider inspection is reconciliation evidence. |
| Workspace paths escape or use the wrong host | One explicit authority, traversal-safe APIs, no fallback. |
| Secret material survives or enters diagnostics | Opaque bounded input, private delivery, no persistence, redaction, negative scans. |
| Remote access expands into fleet management | UDS only; the caller owns tunnels and host selection. |
| Symphony restart redispatches a still-live Remuda attempt | Deterministic attempt/idempotency mapping plus InspectSessions reconciliation before dispatch. |
| Transport timeout is mistaken for Symphony task stall | Transport liveness is separate from caller-owned turn/stall inactivity; use negotiated heartbeat or explicit cancellation. |
| Capacity pressure causes silent fallback or duplicate cross-host work | Typed `capacity_busy`; wait/requeue, and require a new attempt after side effects. |
| Hypothetical backends inflate the first release | Paper mappings only; Tart remains the sole implementation. |
| Physical behavior diverges from mocks | Capacity-one physical smoke and real workload canaries are release gates. |
| A fake workload can hard-code readiness identity that a real image cannot receive safely | Define and negative-test one bounded private pre-readiness launch descriptor; public argv and ordinary environment remain forbidden. |
| A daemon restart loses the in-memory workload or opens a second `tart exec` process | Persist normalized launch state and require a guest-resident single-workload relay before claiming restart-safe attach. |
| Migration creates dual ownership between Remuda and `symphony-runnerd` | Route only new attempts, assign exactly one daemon per attempt, and make rollback affect new dispatch only. |
| Tests mirror implementation details and miss broken user behavior | Acceptance tests enter through the public daemon/client boundary and assert external outcomes. |
| E2E work is deferred until the end | Every backlog slice begins with failing E2E acceptance and cannot close without its evaluation receipt. |

## Design Completeness Matrix

| Dimension | Applies? | Decision | Evidence | Owner |
|---|---|---|---|---|
| user_guarantee | yes | One compatible environment, one workload stream, one workspace authority, reliable cleanup; no premature ready or fallback. | spec: User guarantee | design |
| current_inventory | yes | Current core, daemon, wire protocol, Tart provider, session store, CLI, and tests form the baseline. | doc: `README.md`; doc: `docs/architecture.md` | design |
| state_owner_sot | yes | Durable session owns lifecycle; provider is evidence; host workspace owns files; external issuer owns credentials; caller owns retries. | spec: Sources of truth | architecture |
| lifecycle_create_update_delete | yes | Start, ready, attach, reconnect, stop, destroy, reconciliation, and compensation are explicit. | task: phases 1–3 | remudad |
| existing_instance_backfill | yes | The current store receives a versioned migration; running legacy sessions remain inspectable and stoppable. | task: phase 1 store migration | persistence |
| cross_instance_migration | no | v0.2 does not move live sessions or workspaces between hosts. | reason: host selection and migration are outside the host-local scope | N/A |
| concurrency_races | yes | Attempt id, idempotency, capacity reservation, attach identity, late-writer fencing, and active-lease janitor protection are required. | test: mock fault matrix | remudad |
| provider_broker_boundary | yes | Remuda delivers one opaque payload but does not mint, refresh, authorize, or revoke provider authority. | spec: Bootstrap-secret contract | security |
| no_work_skip_cost | yes | Capability and capacity rejection occur before VM or secret side effects. | test: admission negatives | admission |
| attachments_delivery | yes | v0.2 has no separate attachment product; bounded workspace read reaches the actual caller. | reason: workspace API is the only delivery surface; validation: real canary | workspace |
| observability_readback | yes | Protocol/build identity, session/attempt, phase, capacity, provider resource, metrics, failure phase, and redacted cleanup evidence are named. | validation: Doctor and InspectSessions | observability |
| failure_recovery | yes | Disconnect, daemon restart, external deletion, stop-during-start, disk pressure, stale record, and orphan cleanup are tested. | test: phases 1–3 failure matrix | reliability |
| rollout_rollback | yes | Capacity-one canary, unchanged workspace, and documented previous-path rollback gate release. | task: phase 3 | operations |
| live_canary | yes | Physical start/attach/workspace/restart/cleanup and real workload flows are required. | canary: phases 2–3 | operations |
| test_strategy | yes | Every AC is test-first; L0 contracts, L1 daemon E2E, L2 provider-boundary E2E, L3 physical Tart, L4 consumer E2E, controlled guard negatives, and current receipts are mandatory. | validation: Guarantee-driven implementation rule; validation: phases 0–4 | quality |
| security_quotas | yes | UDS-only default, bounded frames/files/timeouts, exact capabilities, capacity/disk limits, secret redaction, and path confinement apply. | test: protocol and security negatives | security |
| docs_skills_authoring | yes | Quickstart, service template, image contract, runbook, troubleshooting, threat model, and compatibility policy ship together. | task: phase 4 | docs |
| pqi_gate | yes | Each phase reports reliability, state integrity, evidence, operability, maintainability, and delivery delta. | validation: phase closeout | quality |
| implementation_sequence | yes | Contract precedes mock; mock precedes Tart; Tart precedes physical canary; canary precedes public release. | task: Delivery plan | program |
| open_questions | yes | The private launch-descriptor transport, guest relay protocol, supported build-capability identity, and minimum Attacca bridge coordinates remain the next decisions. Bootstrap payloads stay fixed at 32 KiB; framing and symlink policy are already decided. | doc: `symphony-runnerd-gap-analysis.md`; doc: `attacca-integration-plan.md` | project owner |

## Decision checkpoint

The v0.2 boundary remains approved for the current host-local runtime. Phase 0 contract work and
the Mock/L1 implementation slices are complete enough to advance; physical Phase 2B evidence is
the next release-gating decision. Do not treat the current Mock or preflight receipts as a
successful physical Tart workload claim.
