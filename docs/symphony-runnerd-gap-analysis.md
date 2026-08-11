# Symphony runnerd gap analysis

Status: evidence-backed planning input, not a compatibility claim

Date: 2026-08-11

Compared revisions: Remuda working tree based on `2d0a757`; Symphony `vialytics-runtime` at
`af99b8da`

## Executive finding

Remuda and `symphony-runnerd` agree on the most important architectural boundary: a host-local
daemon should own VM admission, provider state, attach transport, and cleanup, while Attacca owns
tracker state, host selection, retry policy, and task outcome. That makes replacement feasible.

They are not yet functionally interchangeable. `symphony-runnerd` has accumulated production
contracts that Remuda does not currently implement: remote workspace leases, guest credential
bridges, a reconnectable stdio boundary, workspace export/retention, deployed-artifact identity,
and physical rollout canaries. Remuda has a cleaner provider-neutral lifecycle and safer public
protocol, but its new declared-workload path is still a fake-Tart proof rather than an executable
physical or restart-safe contract.

The right strategy is a staged replacement of the host-local ownership boundary. It is not a
line-by-line port of `symphony-runnerd`, and it is not a second daemon running beside it for the
same attempt.

## Evidence inventory

The comparison used these active Symphony surfaces:

- `runnerd/protocol-contract.json` and `runnerd/src/api.rs`;
- `runnerd/src/backend/tart.rs`, session state, doctor, janitor, and stdio proxy code;
- `SymphonyElixir.Runnerd.Client` and `Codex.Launcher.MicroVM`;
- `ExecutionAttempt`, `TartAttemptAdmission`, and remote workspace adapters;
- the physical runner protocol canary and Tart recovery contracts;
- recent runnerd/Tart fixes through 2026-08-11, including attach proof, post-stop convergence,
  guest workspace parity, remote workspace identity, and fresh-workspace recovery ordering.

The Remuda comparison used the v2 wire protocol, durable session store, daemon lifecycle, Tart
provider, guest-image contract, guarantee ledger, and the current declared-workload changes.

## Boundary comparison

| Concern | Symphony today | Remuda today | Migration decision |
|---|---|---|---|
| Host selection | Attacca registry and scheduler | Explicitly caller-owned | Keep in Attacca. |
| Host transport | SSH tunnel to runnerd UDS plus stdio proxy | Caller-owned UDS forwarding | Reuse Attacca's tunnel manager with a Remuda client. |
| Session identity | Caller-derived issue + attempt session ID | Daemon-generated session ID plus caller attempt/idempotency keys | Persist the returned Remuda session ID in Attacca; reconcile by attempt/idempotency before retry. |
| Capacity | runnerd lease and policy | Durable admission and `capacity_busy` | Remuda becomes authority; adapter maps the typed result to Attacca wait/requeue. |
| VM lifecycle | Tart backend in runnerd | Tart provider in `remudad` | Replace only after physical parity gates pass. |
| Workload start | Guest command plus stdio proxy and attach acknowledgement | Declared argv plus readiness line in fake Tart | Redesign the physical launch/relay contract before integration. |
| Workspace | Remote Mac workspace, Tart mount, optional export, many SSH file operations | One host-mounted root plus bounded list/stat/read | Start with host-mounted mode. Keep Attacca remote Git/write operations outside Remuda. |
| Credentials | Guest broker bootstrap, AuthBridge session grant, FTL metadata route | One bounded opaque bootstrap seam; physical delivery absent | Add a generic private launch descriptor and prove guest-only delivery; keep credential issuance/revocation in Attacca. |
| Restart recovery | Attacca `ExecutionAttempt` plus runnerd inspection and leases | Durable Remuda record plus provider reconciliation | Preserve both authorities at their layers; define one deterministic cross-layer mapping. |
| Stop ordering | sync/export, revoke, VM delete, tunnel stop, delivery | provider cleanup and bootstrap removal | First integration uses host-mounted workspace; adapter closes workload, revokes external grants, then calls idempotent StopSession. |
| Deployment identity | protocol capabilities, contract hash, binary hash, process generation | protocol version and daemon response metadata | Add explicit build/protocol capability identity before rollout. |
| Operations | Health, doctor, lease list, retention, janitor, physical canary | Doctor, inspect, partial reconciliation | Close the minimum operational parity set before any production canary. |

## P0 contradictions inside the current Remuda workload slice

These are Remuda release blockers even without Attacca.

### No identity source exists before the readiness line

The guest contract requires a workload to emit:

```text
REMUDA_READY v1 <session_id> <attempt_id>

```

The public workload argv is immutable and does not contain either value. Ordinary environment
delivery is intentionally forbidden. The current bootstrap is delivered only after readiness.
Therefore a real workload has no defined way to learn the identity it must acknowledge. The fake
Tart test succeeds by hard-coding the expected IDs, which cannot close a physical guarantee.

Required correction: define one provider-private, bounded, versioned launch descriptor delivered
before workload readiness. A guest-resident launcher may receive it through an owner-only file or
private prelude, start the declared argv without a shell, and require the child/relay to acknowledge
the exact descriptor. Raw identity or credentials must not enter public argv, ordinary environment,
logs, or the reusable image.

### Declared workload state is not restart-safe

The normalized `WorkloadSpec` currently lives in `TartProvider.workloads`, an in-memory map. The
durable record keeps only the request fingerprint, not the workload required to restore provider
behavior. A daemon restart loses the argv and falls back to `/bin/cat` on a later attach. This breaks
immutable replay and can attach a different process to an existing attempt.

Required correction: persist the normalized non-secret workload contract, launch-protocol version,
and provider launch identity in a new store version. Migration must never reinterpret an old record
as a declared workload.

### The host-side `tart exec -i` stream is not a durable attach endpoint

Remuda can reconnect clients to a provider only if the provider can reopen the same workload
transport. Starting a new `tart exec` on each attach would create a second workload. Losing the
daemon or host-side exec process loses the stream even if the VM remains alive.

Required correction: the image needs a guest-resident single-workload launcher/relay with a stable
per-session endpoint. It must reject a second launch for the same attempt, allow transport reattach,
report whether the workload is alive, and remove its private descriptor on terminal cleanup.

### Response-loss lookup is too broad

Attacca can lose a successful StartSession response. The implemented `InspectSessions` request has
no attempt or idempotency filter, so an adapter must fetch and search the entire bounded response.
That does not scale and can fail exactly when reconciliation is most important.

Required correction: implement exact lookup by `attempt_id` and/or `idempotency_key`, with bounded
pagination and an explicit not-found result. Replaying StartSession with the same immutable request
must remain the primary response-loss operation.

## What should not move into Remuda

The following Symphony responsibilities are deliberate caller concerns, not Remuda gaps:

- Jira/Linear state, command approval, planning, retry scheduling, and task outcome;
- worker-host selection, SSH destination inventory, and fleet rollout policy;
- Git clone/fetch/push, multi-repository layout, and remote workspace authoring;
- credential minting, authorization, provider policy, and token revocation;
- Codex app-server protocol interpretation, turn/stall timeout, model usage, and result delivery;
- Symphony dashboards, Workpad messages, and operator workflow.

Remuda may expose typed evidence that helps those owners. It must not create fallback ownership.

## Minimum parity profile for the first Attacca canary

The first canary should intentionally support less than current runnerd:

- one caller-selected Tart host;
- one digest-pinned guest image and one declared Codex app-server workload;
- host-mounted workspace only; no isolated export mode;
- one remote UDS tunnel owned by Attacca;
- exact attempt/idempotency recovery;
- reconnectable opaque stdio;
- a private launch descriptor containing bounded broker/bridge coordinates;
- explicit workload-close, credential revoke, StopSession, and workspace-delivery ordering;
- build/protocol capability validation before allocation;
- capacity-one operation and no fallback after Remuda accepts the attempt.

`RetainSession`, isolated workspace export, FTL-specific protocol fields, Firecracker, and general
service forwarding are not prerequisites unless the selected canary demonstrably requires them.

## Recommended product decision

Keep Remuda's public protocol provider-neutral. Add only capabilities required to make a generic
long-lived workload restart-safe: private launch descriptor, stable guest relay, exact attempt
lookup, explicit build/capability identity, and terminal cleanup evidence. Put Symphony-specific
mapping, broker issuance, remote SSH transport, and Codex semantics in the Attacca adapter.

This yields a credible open-source story: Remuda solves a reusable reliability problem, while the
Attacca integration proves that the abstraction survives a demanding production consumer.
