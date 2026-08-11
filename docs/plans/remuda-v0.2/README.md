# Remuda v0.2 implementation plan set

Status: active implementation plan

Date: 2026-08-11

Current checkpoint: R1 private launch descriptor and its parallel R2 store groundwork. LD-01 (ADR), LD-02 (core validation/redaction),
LD-03 (private canonical codec/framing), and LD-04 (diagnostic redaction) are implemented; the
LD-05 has host/fake-Tart L2 evidence for both bootstrap and fixed-entrypoint attach admission;
guest implementation and L3 physical proof remain open.
GR-01's pure one-workload relay state model is also implemented at L0; it is the required basis
for replacing the legacy per-attach workload launch. GR-02's local Unix-socket fixture now has L2
single-child, duplicate-bootstrap, and terminal-child-exit refusal evidence; GR-03 adds L2
sequential attach/reconnect ownership evidence. Declared Tart attachment now enters only the fixed relay rather than re-executing
workload argv; persistent endpoint byte bridging and production integration remain open. DS-01/DS-02 now have L1
v6-store evidence: durable launch facts and exact declared argv round-trip, v1-v5 records retain
legacy semantics, and a v5 fingerprint that declares a workload fails closed rather than being
reconstructed. Restart reconciliation and production relay reconstruction remain open.

The public conformance corpus now has 26 SHA-256-pinned fixtures and a decode-only validator, plus
ten daemon-process Mock scenarios covering incompatible-Hello rejection before allocation,
capacity, immutable replay, Start/Stop response loss, daemon restart, binary attach/half-close,
attach reconnect, and wrong-credential/identity attach rejection before workload bytes. This is L0/L1 local evidence, not
an independent-client or physical guest claim. IMG-02's deterministic fixture source is executable
and tested, but current physical image work is capacity-gated: Tart is healthy, yet the 50 GiB
cached base sits beside only 29 GiB free space, so no clone/build is attempted without dedicated
storage or an approved compatible smaller image.

## Purpose

This directory turns the product roadmap into independently executable engineering plans. It is
the implementation index for making Remuda a restart-safe Tart workload runtime, proving it through
Attacca, and releasing it as a credible open-source tool.

The higher-level product decisions remain in:

- [product scope and roadmap](../../product-scope-and-roadmap.md);
- [runnerd gap analysis](../../symphony-runnerd-gap-analysis.md);
- [Attacca integration plan](../../attacca-integration-plan.md);
- [open-source adoption plan](../../open-source-adoption-plan.md).

## Reading routes

| Reader | Start here | Continue with |
|---|---|---|
| Implementer | [execution roadmap](00-program/execution-roadmap.md) | relevant component plan, then test catalog |
| Reviewer | [decision register](00-program/decision-register.md) | traceability and affected component plan |
| Test author | [master test strategy](06-quality/master-test-strategy.md) | [test case catalog](06-quality/test-case-catalog.md) |
| Attacca integrator | [adapter design](04-attacca/adapter-design.md) | rollout and conformance kit |
| Operator/release owner | [operator preview](05-operations-adoption/operator-preview.md) | physical canary and adoption execution |

## Plan tree

```text
docs/plans/remuda-v0.2/
├── 00-program/
│   ├── execution-roadmap.md
│   ├── work-breakdown.md
│   └── decision-register.md
├── 01-runtime-foundation/
│   ├── private-launch-descriptor.md
│   ├── durable-workload-state.md
│   └── guest-relay.md
├── 02-physical-tart/
│   ├── image-and-fixture.md
│   └── physical-canary.md
├── 03-conformance/
│   ├── conformance-kit.md
│   └── protocol-evolution.md
├── 04-attacca/
│   ├── adapter-design.md
│   └── rollout-and-migration.md
├── 05-operations-adoption/
│   ├── operator-preview.md
│   └── adoption-execution.md
└── 06-quality/
    ├── master-test-strategy.md
    ├── test-case-catalog.md
    └── requirements-traceability.md
```

## Status vocabulary

| Status | Meaning |
|---|---|
| `planned` | Contract and test destination are named; implementation has not started. |
| `red` | Required executable test exists and fails for the intended missing behavior. |
| `implemented` | Focused tests pass; higher evidence layers may remain open. |
| `proven` | Required L0-L4 evidence and current receipt exist. |
| `blocked` | A named external dependency prevents progress; date pressure is not a blocker. |

No item becomes `proven` from a unit test when its acceptance layer is physical or consumer-level.

## Critical path

```text
R0 stabilize baseline
  -> R1 private launch descriptor
  -> R2 durable workload state
  -> R3 guest single-workload relay
  -> R4 physical Tart image/canary
  -> R5 public conformance kit
  -> R6 disabled Attacca adapter
  -> R7 bounded production canary
  -> R8 operator preview and v0.2 RC
```

Packaging and Mock onboarding may progress beside R1-R4, but no public physical or Attacca claim
can bypass the critical path.

## Work rules

1. Start each task from the named red tests in the catalog.
2. Keep one authority per fact; never introduce a fallback store or duplicate lifecycle owner.
3. Use the public daemon boundary for behavioral acceptance. Private-module tests are supporting
   evidence only.
4. Update the requirement traceability row and an evaluation receipt in the same change that closes
   a guarantee.
5. Do not combine a protocol expansion, store migration, guest-image change, and production rollout
   in one implementation change.
6. A rollback switch affects new dispatch only. It never transfers a live attempt between daemons.

## Completion definition

This plan set is complete when all critical-path increments are proven, every required test ID has
a current result at its declared layer, Attacca has completed the bounded canary twice, operator
install/upgrade/rollback/uninstall receipts exist, and an independent evaluator succeeds using only
public artifacts.
