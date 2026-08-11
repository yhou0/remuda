# Execution roadmap

Status: active sequence — R1 has host/fake-Tart bootstrap and attach-admission evidence; guest
composition remains open while parallel R2 v6-store groundwork has L1 evidence

R0 timing checkpoint: BASE-01 and BASE-02 are implemented. The fake guest-agent failure uses a
phase-specific 2-second command bound, while the dedicated 300ms `list` timeout test retains
control-command timeout coverage. Frozen v1-v5 store fixtures have stable SHA-256 assertions.
Three consecutive 224-test/29-suite workspace runs passed on 2026-08-11; wire-fixture freeze and
CI receipt work remain tracked separately.

## Increment model

The program advances through evidence-gated increments. Estimates are intentionally omitted: a
failed physical or recovery gate stops progression rather than moving risk into a later milestone.

| Increment | Outcome | Depends on | Primary plans | Exit evidence |
|---|---|---|---|---|
| R0 | Repeatably green and truthfully documented baseline | none | work breakdown, master test strategy | full workspace tests pass repeatedly; no timing-only exception |
| R1 | A guest can safely learn exact launch identity before readiness | R0 | private launch descriptor | LD tests green through L2; descriptor leakage scan green |
| R2 | Declared workload and launch facts survive daemon restart | R1 | durable workload state | DS migration/crash/replay tests green through L1/L2 |
| R3 | Reattach reaches the same guest workload after client or daemon loss | R2 | guest relay | GR single-launch/reconnect/restart tests green through L2 |
| R4 | A real Tart image completes the supported lifecycle twice | R3 | image and fixture, physical canary | PT L3 receipts, zero leaks/orphans, capacity reuse |
| R5 | An independent client can prove supported protocol behavior | R4 | conformance kit, protocol evolution | CF corpus passes Rust reference and independent parser |
| R6 | Attacca can use Remuda behind an explicit disabled route | R5 | adapter design | AT Mock/fake production-entrypoint tests green |
| R7 | One bounded Attacca physical profile is safe and reversible | R6 | rollout and migration | zero-token plus real-ticket canaries twice; rollback drill |
| R8 | Operators and external evaluators can install and trust a preview | R4, R7 | operator preview, adoption execution | install/upgrade/rollback/uninstall and independent evaluation receipts |

## R0 — Stabilize the candidate

Scope:

- reproduce and remove the 500 ms fake-Tart clone timing failure;
- keep the declared-workload slice honest: fake validation is not physical proof;
- record exact test count, toolchain, host, and commit identity;
- freeze the baseline store and protocol fixtures used by later migration tests;
- ensure no generated output or secret fixture is present in the candidate.

Exit gate:

- three consecutive full workspace runs pass on the development host;
- one clean CI run passes without ignored physical tests counting as green;
- the focused mismatch test passes under controlled load and its timeout is phase-specific;
- documentation reports the same supported surface as Hello/Doctor.

## R1 — Private launch descriptor

Scope:

- choose and record the descriptor transport;
- define a closed, versioned, bounded descriptor schema;
- deliver session/attempt identity before readiness without public argv or ordinary environment;
- separate non-secret identity from opaque bootstrap bytes;
- implement negative redaction, expiry, permissions, replay, and cleanup behavior.

The recommended design is a fixed guest launcher invoked by the provider. The launcher receives a
private length-framed descriptor over its initial stdin, creates an owner-only per-session directory,
starts the declared argv without a shell, and exposes a stable relay endpoint. The public workload
argv lives inside the descriptor, not the host process list.

Exit gate: [private launch descriptor](../01-runtime-foundation/private-launch-descriptor.md).

## R2 — Durable workload state

Scope:

- add a new store version containing normalized non-secret workload and relay identity;
- migrate every previous store version without inventing a declared workload;
- bind idempotency fingerprint to descriptor/relay protocol version;
- recover or compensate every crash point without `/bin/cat` fallback.

Exit gate: [durable workload state](../01-runtime-foundation/durable-workload-state.md).

## R3 — Guest single-workload relay

Scope:

- add the guest relay state machine and stable endpoint;
- make launch exactly-once per session/attempt;
- allow sequential attach/reconnect without starting another workload;
- distinguish detach, workload exit, relay loss, and explicit stop;
- reconcile daemon restart against guest relay and Tart reality.

Exit gate: [guest relay](../01-runtime-foundation/guest-relay.md).

## R4 — Physical Tart closure

Scope:

- publish the image recipe and fixture source;
- perform clone, boot, descriptor delivery, exact readiness, reconnect, workspace write/read, stop,
  descriptor removal, VM deletion, and capacity reuse;
- inject wrong identity, duplicate launch, daemon restart, client disconnect, and cleanup failure;
- record two consecutive successful runs on the same release candidate.

Exit gate: [physical canary](../02-physical-tart/physical-canary.md).

## R5 — Public conformance

Scope:

- publish canonical wire fixtures and expected typed decisions;
- provide a process-level driver with no private Rust dependency;
- implement exact attempt/idempotency lookup and bounded pagination;
- define capability/build identity and protocol compatibility policy;
- prove at least one independently implemented decoder/client path.

Exit gate: [conformance kit](../03-conformance/conformance-kit.md).

## R6 — Disabled Attacca adapter

Scope:

- add a framed Elixir client and one adapter boundary;
- reuse existing host, tunnel, workspace, broker, and result owners;
- persist Remuda session identity in the existing execution-attempt record;
- route response-loss, restart, stop/reset, dashboard, and workspace lease behavior through the
  adapter;
- keep all `remuda_tart` routing disabled by default.

Exit gate: [adapter design](../04-attacca/adapter-design.md).

## R7 — Bounded Attacca rollout

Scope:

- install on one Mac and validate artifact/protocol/image identity;
- run shadow diagnostics with no VM side effects;
- run zero-token and allowlisted real-ticket canaries;
- rehearse rollback for new dispatch while completing existing Remuda attempts;
- observe two release cycles before retiring any runnerd path.

Exit gate: [rollout and migration](../04-attacca/rollout-and-migration.md).

## R8 — Operator and open-source preview

Scope:

- signed/checksummed packages and launchd lifecycle;
- one config file, status, drain, logs, dry-run orphan inspection, and uninstall;
- compatibility window, release process, support policy, and public case study;
- independent evaluator and contributor-ready Mock tasks.

Exit gate: [operator preview](../05-operations-adoption/operator-preview.md) and
[adoption execution](../05-operations-adoption/adoption-execution.md).

## Parallel work policy

Allowed parallel work:

- Mock onboarding, documentation navigation, package skeleton, and deterministic fixtures;
- conformance fixture format design while the physical protocol remains unchanged;
- Attacca inventory and red test construction without production routing.

Forbidden parallel work:

- implementing the production Attacca launcher before R4/R5 contracts are stable;
- starting a Remuda shadow VM while runnerd owns the same attempt;
- publishing a physical-workload claim before the guest relay and restart receipt;
- adding a second provider to avoid Tart closure work.
