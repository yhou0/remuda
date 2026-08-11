# Attacca integration and runnerd replacement plan

Status: proposed execution plan; implementation must start with red compatibility tests

Date: 2026-08-11

Dependency: [Symphony runnerd gap analysis](symphony-runnerd-gap-analysis.md)

Detailed execution: [Remuda v0.2 implementation plan set](plans/remuda-v0.2/README.md), especially
the [Attacca adapter design](plans/remuda-v0.2/04-attacca/adapter-design.md),
[rollout plan](plans/remuda-v0.2/04-attacca/rollout-and-migration.md), and
[test catalog](plans/remuda-v0.2/06-quality/test-case-catalog.md).

## Goal

Use Remuda as the sole host-local Tart session owner for a bounded Attacca canary, then expand only
after it proves safer and easier to operate than `symphony-runnerd`.

Positive guarantee: for one Attacca execution attempt, a caller-selected Mac runs at most one
digest-pinned VM and one Codex workload; Attacca may reconnect or restart without duplicating it,
and terminal cleanup leaves the workspace deliverable and the capacity slot reusable.

Negative guarantee: the adapter never silently falls back to local execution or another host after
Remuda has accepted an attempt, never lets both daemons own the same attempt, and never reports a
ready agent before the exact guest workload and attach transport are proven.

## Architecture decision

```text
Attacca tracker/scheduler/retry SoT
        |
        | host selection + immutable execution attempt
        v
Attacca Remuda adapter
        |
        | caller-owned SSH UDS tunnel + Remuda v2 protocol
        v
remudad on the selected Mac
        |
        | admission + durable session + Tart + guest relay + cleanup
        v
one VM + one workload + one host-mounted workspace
```

The adapter belongs in the Symphony repository because it maps Attacca types and policy. The
Remuda repository owns protocol conformance fixtures and a language-neutral compatibility corpus.
No Attacca module links private Rust crates.

## State ownership and identity mapping

| Fact | Owner | Required durable mapping |
|---|---|---|
| Tracker command and desired task lifecycle | Attacca | existing command/issue records |
| Cross-host execution attempt and cleanup phase | Attacca `ExecutionAttempt` | `attempt_id`, selected host, Remuda session ID, idempotency key, last confirmed Remuda phase |
| Host-local session lifecycle and capacity | Remuda | session record and provider resource identity |
| Provider reality | Tart, observed by Remuda | VM identity and guest relay observation |
| Workspace contents | selected Mac host-mounted root | exact root and checkout-relative identity |
| Workload liveness and byte stream | guest relay | exact session/attempt acknowledgement |
| Credential authority | Attacca broker/AuthBridge | token/grant IDs and revocation state; no raw secret in either durable record |
| Retry and task outcome | Attacca | existing policy and result records |

Identity derivation:

- `attempt_id` is the existing immutable Attacca execution-attempt ID;
- `idempotency_key` is a deterministic versioned hash of Attacca system, project, issue, command,
  attempt, selected host, and adapter contract version;
- Remuda returns `session_id`; Attacca persists it before declaring the VM phase complete;
- a changed host, image, workspace, workload, or adapter contract requires a new attempt and key;
- a lost response first replays the identical StartSession request, then performs exact lookup;
- no code constructs a Remuda session ID from the issue ID.

## Phase 0 — Make the Remuda workload contract physically possible

Deliverables:

1. Replace the impossible readiness dependency with a provider-private launch descriptor delivered
   before readiness. Specify version, bounds, permissions, redaction, expiry, and removal.
2. Add a guest-resident launcher/relay fixture that starts exactly one shell-free argv, acknowledges
   exact session/attempt identity, keeps a stable attach endpoint, and reports terminal status.
3. Persist normalized workload and launch metadata in a versioned store migration. Remove the
   in-memory workload registry as an authority.
4. Add exact InspectSessions filtering/pagination and advertise protocol capabilities plus daemon
   build identity in Hello/Doctor.
5. Stabilize the timing-sensitive fake-Tart negative test and add daemon-restart tests that prove a
   declared workload never falls back to `/bin/cat` or starts twice.
6. Publish a digest-pinned fixture image and record two consecutive capacity-one physical receipts.

Exit gate:

- workload identity comes from the private descriptor, not hard-coded test data;
- daemon restart reconnects to the same guest relay without a new workload process;
- wrong identity, missing descriptor, duplicate launch, relay loss, and stale descriptor all fail
  typed and cleanly;
- the current full workspace test suite is repeatably green, not green only on isolated rerun;
- two physical runs produce a workspace result and leave zero VM, relay, descriptor, token marker,
  child process, or occupied capacity slot.

## Phase 1 — Publish a runnerd compatibility corpus

Deliverables:

1. Check in provider-neutral JSON request/response fixtures for start replay, exact lookup, attach,
   reconnect, capacity busy, stop, and restart recovery.
2. Add a small process-level conformance driver usable from Rust and Elixir. It launches a real
   daemon, communicates only over the public UDS protocol, and records bounded evidence.
3. Define the error mapping from Remuda classes to Attacca decisions:
   author-actionable, capability-unsatisfiable, capacity-wait, transient-retry, and terminal
   workload failure.
4. Define the host-mounted cleanup sequence: close workload transport, observe workspace, revoke
   Attacca-owned grants, call idempotent StopSession, confirm terminal resource absence, then permit
   Attacca workspace cleanup or delivery.
5. Add a compatibility table covering current runnerd capabilities and explicitly marking each as
   replaced, adapter-owned, deferred, or not applicable.

Exit gate: the corpus fails against a deliberately incomplete adapter, passes against the Mock
daemon, and has no dependency on private Remuda Rust types.

## Phase 2 — Build the disabled-by-default Attacca adapter

Deliverables in the Symphony repository:

1. Add a `Remuda.Client` implementing framed Hello-first v2 requests, bounded responses, attach
   frames, safe logging, and exact typed error decoding.
2. Add a launcher adapter behind an explicit per-host runtime kind such as `remuda_tart`; existing
   `tart` hosts continue to use `symphony-runnerd`.
3. Reuse the existing remote tunnel and workspace placement owners. Do not add a second SSH or
   workspace-layout implementation.
4. Persist Remuda identity in the existing `ExecutionAttempt` metadata and route admission recovery,
   operator stop/reset, workspace lease checks, and dashboard readback through one adapter boundary.
5. Deliver the guest broker/AuthBridge inputs through the Remuda private descriptor while leaving
   issuance, scope, refresh policy, and revocation in Attacca.
6. Add production-entrypoint tests for response loss, Attacca restart, disconnect/reconnect, long
   silence, full capacity, operator stop, tracker deactivation, and failure after provider side
   effects.

Exit gate: fake-provider and Mock-daemon tests prove there is one retry owner, one cleanup owner per
layer, no hidden fallback, and no raw credential in argv, environment, logs, fixtures, or state.

## Phase 3 — Physical shadow and canary rollout

Shadow mode means observation without duplicate ownership. It may compare doctor, capabilities,
image identity, disk, and capacity before dispatch. It must not create a Remuda VM while runnerd owns
the attempt.

Rollout steps:

1. Install signed/checksummed Remuda artifacts and the pinned guest image on one existing Mac.
2. Register a separate disabled `remuda_tart` host capability or canary route; do not mutate all
   current Tart hosts.
3. Run Doctor and protocol/build compatibility through the real Attacca tunnel.
4. Run a zero-token fixture canary through the production launcher entrypoint.
5. Run one allowlisted real ticket twice, including one forced Attacca restart and one attach
   disconnect/reconnect.
6. Verify dashboard/readback delivery, workspace result, credential revocation, terminal StopSession,
   VM absence, relay absence, and capacity-one reuse.

Rollback: disable the `remuda_tart` route for new attempts. Existing Remuda attempts remain owned by
Remuda until reconciled and stopped; they must never be handed to runnerd. Rollback does not rewrite
attempt IDs or reuse side-effected attempts on another host.

Exit gate: two consecutive real canaries pass, and operator diagnosis requires no direct store edit,
manual Tart cleanup, or unstructured log inference.

## Phase 4 — Replace runnerd for the bounded profile

Only after Phase 3:

1. make Remuda the default for the selected host/profile while retaining a dispatch-time, pre-side-
   effect rollback switch;
2. observe at least two release cycles with zero duplicate attempts, orphan VMs, leaked credentials,
   or workspace-loss incidents;
3. remove the corresponding runnerd deployment and protocol paths only after no durable attempt or
   operator action references them;
4. decide separately whether isolated workspace export, retention, FTL metadata, or another profile
   justifies a generic Remuda capability.

This phase does not authorize a repository-wide runnerd deletion.

## Test and evidence matrix

| Scenario | Remuda layer | Attacca layer | Physical requirement |
|---|---|---|---|
| identical StartSession replay after lost response | L1 | adapter integration | one canary |
| caller restart before session ID persistence | L1 exact lookup | attempt recovery owner | one canary |
| daemon restart with live workload | L2 guest relay | adapter reattach | required twice |
| capacity one already occupied | L1 admission | wait/requeue, no fallback | required |
| attach disconnect and long silence | L1/L2 | no task-stall inference | required |
| wrong guest identity or duplicate launch | L2 | typed startup failure | required |
| workspace write and terminal delivery | L2/L3 | normal result path | required |
| external grant revocation failure | redacted bootstrap cleanup | retry without VM duplication | fixture plus canary-safe path |
| StopSession response loss | idempotent terminal readback | cleanup recovery | required |
| selected Mac disappears after side effects | provider evidence | preserve attempt; explicit new attempt decision | controlled test |

## Design Completeness Matrix

| Dimension | Applies? | Decision | Evidence | Owner |
|---|---|---|---|---|
| user_guarantee | yes | One Attacca attempt maps to at most one Remuda VM/workload and remains recoverable; no fallback after acceptance. | spec: Goal; validation: phases 0–3 | joint design |
| current_inventory | yes | Compared active runnerd, Elixir launcher/recovery, remote workspace, broker, canary, and Remuda implementation. | doc: `symphony-runnerd-gap-analysis.md` | design |
| state_owner_sot | yes | Attacca owns cross-host intent; Remuda owns host lifecycle; guest relay owns stream; workspace and broker retain their authorities. | spec: State ownership and identity mapping | architecture |
| lifecycle_create_update_delete | yes | Replay, attach, reconnect, stop, revoke, delete, delivery, and adapter retirement are ordered. | task: phases 0–4 | joint implementation |
| existing_instance_backfill | yes | Existing runnerd attempts stay on runnerd; only new explicitly routed attempts use Remuda. | task: phases 2–4 | Attacca rollout |
| cross_instance_migration | no | Live attempts are never moved between daemons or hosts. | reason: side-effected attempts retain their original owner until terminal | N/A |
| concurrency_races | yes | Attempt lease, idempotency replay, exact lookup, late responses, stop/restart, and cleanup races have named tests. | test: Test and evidence matrix | joint quality |
| provider_broker_boundary | yes | Attacca issues/revokes authority; Remuda transports bounded private bootstrap and never becomes credential issuer. | spec: architecture and phase 2 | security |
| no_work_skip_cost | yes | Shadow checks allocate nothing; full capacity waits; disabled routes do not tunnel or start a VM. | validation: phases 2–3 | Attacca admission |
| attachments_delivery | yes | The real workspace/result path is verified before terminal delivery and cleanup. | validation: physical canary | Attacca result delivery |
| observability_readback | yes | Attempt, host, Remuda session, protocol/build, phase, capacity, provider, cleanup, and next action reach existing operator surfaces. | task: phases 2–3 | operations |
| failure_recovery | yes | Response loss, both daemon restarts, relay loss, provider loss, revoke failure, and Stop response loss are covered. | test: matrix | joint reliability |
| rollout_rollback | yes | Separate runtime kind, allowlist, no dual ownership, and new-dispatch rollback are explicit. | task: phase 3 | Attacca deploy |
| live_canary | yes | Zero-token and real-ticket canaries run twice through the production entrypoint. | canary: phase 3 | operations |
| test_strategy | yes | Red corpus, Mock public boundary, provider fixture, physical Tart, and real consumer layers are required. | validation: phases 0–3 | quality |
| security_quotas | yes | Bounded protocol/descriptor, UDS+SSH boundary, exact capability/disk/capacity checks, and seeded-secret scans apply. | test: phases 0–3 | security |
| docs_skills_authoring | yes | Remuda integration guide plus Symphony architecture, behavior, operations, deployment, and authoring surfaces change together. | task: phases 1–3 | docs |
| pqi_gate | yes | Symphony implementation reports affected-package PQI delta; Remuda reports guarantee-ledger delta and receipts. | validation: each phase closeout | quality |
| implementation_sequence | yes | Remuda contract repair precedes corpus, adapter, physical canary, defaulting, and retirement. | task: phases 0–4 | program |
| open_questions | yes | Private descriptor transport and minimum bridge coordinates are resolved by Phase 0 tests; isolated export/retention remain explicitly deferred. | doc: Phase 0 decision record | maintainers |

## Definition of success

The integration succeeds when a normal Attacca operator can select a Remuda-backed Mac, observe a
real ticket from allocation through cleanup, recover either daemon, and diagnose failure using typed
readback—without knowing Tart command syntax or manually deleting a VM. Popularity is a downstream
effect of making that evidence reproducible for non-Attacca consumers, not a substitute for it.
