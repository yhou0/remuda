# Attacca rollout and migration plan

Status: planned

## Rollout invariant

Exactly one daemon owns each attempt. Existing `symphony-runnerd` attempts finish or are cleaned by
runnerd. New allowlisted `remuda_tart` attempts are owned by Remuda. No live attempt is imported,
converted, or retried through the other daemon.

## Pre-rollout inventory

Before installing or routing:

- list current runnerd hosts, versions, protocol/build identities, active leases, durable attempts,
  workspace modes, images, and canary routes;
- classify runnerd capabilities as replaced, adapter-owned, deferred, or excluded;
- verify the selected first profile uses host-mounted workspace;
- confirm guest broker/AuthBridge requirements for the exact canary workload;
- capture current startup/attach/cleanup timing and incident baseline;
- ensure no current attempt will be mistaken for a Remuda attempt by naming or metadata.

## Deployment stages

### Stage 0 — Installed but unreachable from dispatch

- install release-candidate binaries, launchd service, state/socket paths, and image;
- validate local Doctor, file ownership, protocol/build/capabilities, disk, and zero sessions;
- runner registry remains unchanged; no Attacca tunnel or allocation.

### Stage 1 — Shadow diagnostics only

- add a disabled registry entry or diagnostic route;
- perform SSH reachability, UDS Hello/Doctor, artifact/image/capability/disk/capacity comparison;
- create no workspace, bootstrap, session, VM, or token;
- deliver typed shadow evidence to existing deploy/operator surfaces.

### Stage 2 — Zero-token canary

- route one synthetic/fixture command to `remuda_tart`;
- use no external provider credential;
- prove start, attach, reconnect, daemon restart, workspace write/read, stop, and capacity reuse;
- disable route immediately on unexpected authority/cleanup evidence.

### Stage 3 — Allowlisted real ticket

- explicit issue/profile allowlist and one host;
- run twice, including forced Attacca restart and attach disconnect;
- verify broker/AuthBridge issuance/revocation, Codex stream, result delivery, dashboard evidence,
  StopSession, and zero residue;
- no percentage rollout until both runs close.

### Stage 4 — Bounded profile default

- make Remuda default only for the selected host/profile;
- preserve pre-side-effect switch back to runnerd for new attempts;
- observe two release cycles and compare reliability/operability metrics;
- retain current runnerd deployment for other profiles.

### Stage 5 — Targeted retirement

- prove no active/durable attempt references the old path;
- remove only the selected profile's runnerd deployment/config/tests;
- preserve historical receipts and migration documentation;
- decide additional capabilities/profile migration independently.

## Rollback

Trigger conditions:

- build/capability/image mismatch;
- duplicate session/workload evidence;
- uncertain response-loss recovery;
- workspace delivery or secret-boundary violation;
- orphan VM/relay/private file;
- operator cannot identify safe next action;
- failure rate/timing exceeds the declared canary budget.

Procedure:

1. disable `remuda_tart` for new dispatch;
2. enumerate all Remuda attempts by exact durable identity;
3. allow healthy attempts to complete or invoke their Remuda cleanup path;
4. do not send those attempts to runnerd or another host;
5. verify zero Remuda resources and deliver/retain workspaces;
6. record rollback receipt and root cause before another enablement.

Rollback of binaries/state uses the operator preview plan and must keep the store version readable.

## Existing-instance and cross-instance policy

- no backfill changes the runtime owner of existing attempts;
- registry/config backfill adds explicit runtime kind only;
- old rows without Remuda metadata remain runnerd/local according to their existing owner;
- moving Attacca control-plane instances must carry `ExecutionAttempt` metadata and preserve selected
  host/session identity before resuming reconciliation;
- moving Remuda state between Macs is out of scope; a host loss produces terminal provider evidence
  and an explicit new attempt decision.

## Canary evidence

Each canary records Attacca and Remuda revisions, adapter/corpus version, host registry selection,
workspace identity, attempt/idempotency/session IDs, build/image/capability evidence, lifecycle
timestamps, fixture/real result, credential IDs/revocation status, terminal cleanup, dashboard
delivery, and baseline/final resource counts.

## Acceptance gate

- shadow mode has provable zero allocation/default cost;
- zero-token and real-ticket canaries pass twice;
- forced restart/reconnect and response/Stop loss converge to one attempt;
- rollback for new dispatch is rehearsed while a Remuda attempt remains live;
- no runnerd removal occurs until durable and live inventory is empty for the bounded profile;
- operators can perform the whole procedure from documented surfaces.

## Design Completeness Matrix

| Dimension | Applies? | Decision | Evidence | Owner |
|---|---|---|---|---|
| user_guarantee | yes | One daemon owns each attempt; rollout and rollback never duplicate or transfer a side-effected workload. | spec: Rollout invariant; validation: Acceptance gate | rollout design |
| current_inventory | yes | Inventory runnerd hosts, leases, attempts, workspaces, images, routes, capabilities, and timings before mutation. | task: Pre-rollout inventory | rollout |
| state_owner_sot | yes | Runtime owner is immutable per attempt; registries route new work, durable attempt/session records own existing work. | spec: Rollout invariant; spec: Existing-instance policy | architecture |
| lifecycle_create_update_delete | yes | Install, shadow, canary, default, disable, cleanup, and targeted retirement are explicit stages. | task: Deployment stages | deploy |
| existing_instance_backfill | yes | Backfill adds explicit runtime kind only; old attempts keep current owner. | spec: Existing-instance policy | Attacca registry |
| cross_instance_migration | yes | Control-plane migration carries ExecutionAttempt metadata; Remuda state never moves between Macs in this plan. | scenario: Existing-instance and cross-instance policy | operations |
| concurrency_races | yes | Route disable, rollback, retry, stop, and retirement inventory races with live attempts are tested. | test: ROL-019..024 | quality |
| provider_broker_boundary | yes | Real canary verifies existing broker/AuthBridge owners; rollout never places provider authority in Remuda policy. | canary: ROL-011..018 | security |
| no_work_skip_cost | yes | Stages 0-1 and disabled route create no workspace, token, session, or VM. | test: ROL-001..005 | deploy |
| attachments_delivery | yes | Real-ticket canary includes workspace/result and dashboard/receipt delivery before closeout. | canary: ROL-010..016 | result delivery |
| observability_readback | yes | Every stage records build/image/capability, route, attempt/session, lifecycle, cleanup, and final resource evidence. | doc: Canary evidence | operations |
| failure_recovery | yes | Trigger conditions and rollback retain exact attempt ownership and complete/clean each Remuda attempt. | spec: Rollback; test: ROL-019..022 | reliability |
| rollout_rollback | yes | Five progressive stages and a new-dispatch rollback procedure are the core design. | task: Deployment stages; task: Rollback | deploy |
| live_canary | yes | Zero-token and real-ticket canaries include restart, reconnect, capacity, credential, stop, and host-loss cases. | canary: ROL-006..018 | operations |
| test_strategy | yes | Shadow, physical, production-entrypoint, rollback, retirement, and controlled negative cases are cataloged. | validation: master test strategy; test: ROL-001..024 | quality |
| security_quotas | yes | Exact allowlist/host/capacity and secret/credential cleanup gates precede enablement. | canary: ROL-004, ROL-014, ROL-017..018 | security |
| docs_skills_authoring | yes | Deployment, operations, host-profile authoring, behavior, and public migration/case-study docs are required. | task: Stage 3-5 closeout docs | docs |
| pqi_gate | yes | Each Symphony rollout change reports PQI and hard-stop evidence before deploy. | validation: stage closeout | quality |
| implementation_sequence | yes | Install -> shadow -> fixture -> real ticket -> bounded default -> targeted retirement. | task: Deployment stages | program |
| open_questions | yes | Signing/distribution identity and first-canary bridge minimum remain OPEN-08/OPEN-07 before Stage 0/3. | doc: decision register OPEN-07/OPEN-08 | maintainers |
