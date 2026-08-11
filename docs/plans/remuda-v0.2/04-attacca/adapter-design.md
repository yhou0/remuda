# Attacca adapter detailed design

Status: planned; disabled by default

## Scope

Implement one Symphony/Attacca runtime adapter for Remuda-backed Tart hosts. Attacca keeps tracker,
dispatch, host registry, SSH tunnel, workspace, broker/AuthBridge, Codex protocol, retry, result, and
dashboard ownership. Remuda owns host-local session admission, VM/workload/relay state, attach, and
cleanup.

## Proposed modules in Symphony

Names are illustrative and should follow local package conventions:

| Module | Responsibility |
|---|---|
| `Runner.Remuda.Client` | framed v2 Hello/control/attach client, bounds, typed decoding |
| `Runner.Remuda.ProtocolContract` | required capabilities and fixture/corpus identity |
| `Codex.Launcher.Remuda` | map existing launcher contract to one Remuda session |
| `Orchestrator.RemudaAttemptAdmission` | exact replay/lookup/reconciliation before allocation |
| `Runner.RemudaLeases` | workspace-destructive-operation guard from Remuda session evidence |
| `Runner.RemudaReadback` | normalize operator/dashboard fields |

There must be one adapter facade used by launcher, admission, stop/reset, leases, and readback. Do
not scatter raw Remuda requests across existing modules.

## Configuration

Per-host registry fields:

- runtime kind `remuda_tart`;
- SSH destination and remote UDS path;
- required Remuda protocol/capabilities/build allowlist;
- image digest and guest workspace declaration;
- disabled/enabled/canary routing state;
- health freshness and disk/capacity thresholds.

Default and unknown runtime kinds do not select Remuda. Configuration mismatch fails before tunnel
or workspace/VM allocation.

## Start flow

1. Tracker dispatch and semantic capability owners choose an existing Mac host.
2. Existing workspace owner creates/verifies the remote container/checkout.
3. Attacca creates and persists one immutable `ExecutionAttempt` with host and adapter contract.
4. Adapter opens the existing SSH UDS tunnel and performs Hello/Doctor capability/build validation.
5. Adapter mints required guest broker/AuthBridge material through existing authorities.
6. Adapter sends one StartSession request with deterministic idempotency key, exact image/workload,
   host-mounted workspace, capabilities, and bounded bootstrap.
7. On response, adapter persists returned Remuda session ID before recording VM-ready phase.
8. Adapter attaches and waits for exact relay/workload acknowledgement before returning a Codex port.
9. Existing AppServer owns Codex semantics and liveness.

If step 6 response is lost, repeat the identical request. If uncertainty remains, exact lookup by
attempt/idempotency runs before any new start.

## Identity mapping

```text
attempt_id = existing Attacca execution-attempt identity
idempotency_key = hash(
  adapter-contract-version,
  Attacca system/project/issue/command/attempt,
  selected host,
  workspace authority,
  image digest,
  workload fingerprint
)
session_id = value returned by Remuda and persisted by Attacca
```

The raw bootstrap, attach token, and broker/AuthBridge capability never enter `ExecutionAttempt`
metadata. Only non-secret IDs, expiry, and revoke status may be durable.

## Attach and liveness

- adapter exposes the Remuda attach stream as the existing launcher Port abstraction;
- startup waits for exact attach acknowledgement before AppServer sees the Port;
- client/Port disconnect is not Session stop;
- healthy silence remains governed by Attacca turn/stall policy, not a Remuda default idle cutoff;
- reconnect first inspects the exact session and then attaches to the same relay/workload;
- protocol/application errors remain separated from transport/provider failures.

## Stop and result ordering

For the first host-mounted profile:

1. stop/close AppServer workload interaction and retain terminal reason;
2. verify workspace result/readback required for delivery;
3. revoke Attacca-owned guest broker/AuthBridge grants, retrying through their existing owners;
4. call idempotent Remuda StopSession;
5. require terminal cleanup evidence and resource absence;
6. close SSH tunnel;
7. mark execution attempt delivered and permit outer workspace cleanup/result flow.

If revoke fails, do not create another VM and do not lose the original attempt identity. If
StopSession response is lost, repeat StopSession and exact inspect. Workspace cleanup never precedes
terminal Remuda evidence.

## Error mapping

| Remuda result | Attacca decision |
|---|---|
| author-actionable | fail/hand off with exact correction; unchanged retry forbidden |
| capability-unsatisfiable | park or select another host only before side effects under caller policy |
| capacity-busy | bounded wait/requeue; no local fallback |
| transient before accepted side effect | bounded identical retry |
| response/authority uncertain | exact reconcile; new dispatch blocked |
| workload terminal | task outcome/new immutable attempt decision |
| Stopping/cleanup incomplete | retry cleanup with capacity protected |
| provider loss after side effects | preserve failed attempt; explicit new-attempt decision |

## Required production-entrypoint tests

AT-001 through AT-050 cover client parsing/bounds, configuration no-work paths, identity mapping,
response loss, caller restart, daemon restart, capacity, attach/reconnect/silence, broker/revoke
failure, Stop response loss, operator stop/reset, workspace lease guards, dashboard readback, and no
fallback. Private pure-function tests support but do not replace launcher/orchestrator entrypoint
tests.

## Acceptance gate

- disabled route allocates nothing and changes no current runnerd behavior;
- every lifecycle consumer uses one adapter facade;
- exact replay/recovery creates at most one Remuda session/workload;
- credentials remain outside argv/environment/logs/durable state;
- operator readback names attempt, host, session, phase, authority, failure, and next action;
- conformance corpus passes from the real Elixir client.

## Design Completeness Matrix

| Dimension | Applies? | Decision | Evidence | Owner |
|---|---|---|---|---|
| user_guarantee | yes | One Attacca attempt maps to at most one Remuda session/workload; no ready before proof or fallback after acceptance. | spec: Scope, Start flow, Acceptance gate | joint design |
| current_inventory | yes | Reuse current host registry, tunnel, workspace, ExecutionAttempt, broker/AuthBridge, AppServer, result, and dashboard owners. | doc: Proposed modules; doc: runnerd gap analysis | design |
| state_owner_sot | yes | Attacca owns cross-host intent; Remuda owns host session; workspace, relay, broker, and AppServer retain named authority. | spec: Scope; spec: Identity mapping | architecture |
| lifecycle_create_update_delete | yes | Start, replay, attach, reconnect, revoke, stop, delivery, and terminal cleanup are ordered. | spec: Start flow; spec: Stop and result ordering | joint implementation |
| existing_instance_backfill | yes | Existing attempts without Remuda metadata retain their current runtime owner; only new explicit routes use Remuda. | task: rollout Stage 2 onward | rollout |
| cross_instance_migration | no | No live attempt/session moves between runnerd, Remuda, hosts, or control-plane instances. | reason: side-effected attempts retain one owner until terminal | N/A |
| concurrency_races | yes | Replay, retry/recovery, two attaches, stop/disconnect, tracker deactivation, and operator races have stable cases. | test: AT-017..050 | quality |
| provider_broker_boundary | yes | Attacca issues/revokes authority; Remuda transports bounded private material and never mints policy. | spec: Start flow; spec: Stop and result ordering | security |
| no_work_skip_cost | yes | Disabled, non-Remuda, no-work, stale-health, and shadow paths allocate no token/session/workspace/VM. | test: AT-011..016 | admission |
| attachments_delivery | yes | Workspace result is verified before revoke/stop and existing result delivery remains authoritative. | test: AT-037, AT-043..044 | result delivery |
| observability_readback | yes | Attempt, host, session, build, capability, phase, authority, failure, cleanup, and next action reach existing surfaces. | task: `Runner.RemudaReadback`; test: AT-045..047 | operations |
| failure_recovery | yes | Response loss, both daemon restarts, relay/VM loss, revoke failure, Stop loss, and delivery failure are covered. | test: AT-019..024, AT-027..044 | reliability |
| rollout_rollback | yes | Adapter is disabled by default; explicit route and new-dispatch rollback prevent ownership transfer. | doc: rollout and migration plan | deploy |
| live_canary | yes | Zero-token and allowlisted real-ticket canaries run twice after fixture gates. | canary: ROL-006..018 | operations |
| test_strategy | yes | Conformance fixtures, production entrypoints, physical supported profile, negatives, and mutation guards are required. | validation: master test strategy; test: AT-001..050 | quality |
| security_quotas | yes | Bounded wire/descriptor, UDS+SSH, exact capacity/disk/capability, redaction, and seeded-marker scans apply. | test: AT-002..005, AT-035..040 | security |
| docs_skills_authoring | yes | Symphony architecture, behavior, operations, deployment, profile authoring, and Remuda integrator docs move together. | task: R6/R7 documentation slice | docs |
| pqi_gate | yes | Symphony reports affected-package PQI delta; Remuda reports guarantee/receipt delta. | validation: each Attacca implementation closeout | quality |
| implementation_sequence | yes | Corpus/client precede disabled route, identity/recovery, attach, credential/stop, readback, and canary. | task: AT-01..AT-06; doc: execution roadmap | program |
| open_questions | yes | Minimum first-canary broker/AuthBridge coordinates remain OPEN-07; broader service forwarding is deferred. | doc: decision register OPEN-07 | maintainers |
