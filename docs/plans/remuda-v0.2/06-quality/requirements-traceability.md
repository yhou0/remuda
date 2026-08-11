# Requirements traceability matrix

Status: active mapping

## Existing v0.2 guarantees

| Guarantee | Implementation plans | Minimum cases | Required receipt | Current next action |
|---|---|---|---|---|
| G-01 Hello before side effects | protocol evolution, conformance kit | CF-001..005 | L1 protocol | add build/capability negotiation |
| G-02 bounded non-secret Doctor | image/fixture, operator preview | PT-001..005, OPS-011 | L2/L3 Doctor | add relay/image/disk facts |
| G-03 one idempotent attempt | durable state, conformance | DS-003, DS-006..009, CF-008 | L1/L2 idempotency | structured v6 replay/lookup |
| G-04 exact capabilities/resources | protocol evolution, physical canary | CF-003, CF-017, PT-002..006 | L1/L3 admission | capability advertisement and disk gate |
| G-05 ready after exact proof | descriptor, relay, physical | LD-007..011, GR-011..012, PT-007..008, PT-021 | L2/L3 attach | close pre-readiness identity channel |
| G-06 reconnect same workload/silence | relay, physical | GR-013..020, PT-011..012, PT-019 | L2/L3 reconnect | build stable guest relay |
| G-07 workspace confinement/preservation | physical, Attacca adapter | PT-010, PT-013, PT-026, AT-042..044 | L3/L4 workspace | physical write/read and terminal ordering |
| G-08 bootstrap secrecy/removal | descriptor, relay | LD-012..016, GR-033, PT-027, AT-035..038 | L2-L4 secret scan | decide descriptor bootstrap transport |
| G-09 idempotent cleanup/capacity reuse | relay, physical, operator | GR-027..032, PT-013..014, PT-023..025 | L2/L3 cleanup | relay/VM ordered cleanup |
| G-10 restart/provider loss no duplicate | durable state, relay, physical | DS-017..024, GR-019..026, PT-015..020 | L1-L3 restart | v6 and relay inspection |
| G-11 bounded typed protocol | descriptor, conformance | LD-002..008, CF-001..007, CF-012 | L0/L1 bounds | publish canonical corpus |
| G-12 physical Tart guarantee | image, physical canary | PT-001..030 | L3 physical | build image/relay and run twice |
| G-13 Attacca response/restart/failover | adapter, rollout | AT-017..050 | L4 compatibility | only after R4/R5 |

## Additional load-bearing requirements

| ID | Requirement | Owner | Tests | Evidence layer |
|---|---|---|---|---|
| R-LD-01 | Identity reaches guest before readiness only through private descriptor. | relay/Tart provider | LD-001..016 | L2/L3 |
| R-DS-01 | Workload/relay immutable facts are one durable SoT. | session store | DS-001..024 | L1/L2 |
| R-GR-01 | One session starts at most one child. | guest relay | GR-003..005, GR-019..026 | L2/L3 |
| R-GR-02 | Reattach reaches same child or reports explicit loss. | guest relay/provider | GR-011..024, PT-011..020 | L2/L3 |
| R-CF-01 | Independent consumers can prove protocol and decisions. | conformance | CF-001..024 | L1 plus independent client |
| R-AT-01 | One Attacca attempt maps to one Remuda session/workload. | Attacca adapter | AT-017..024 | L4 |
| R-AT-02 | No fallback or daemon transfer after side effects. | Attacca admission/rollout | AT-022..024, AT-048..050 | L4 |
| R-AT-03 | Credential revoke, Remuda stop, and workspace delivery are ordered/recoverable. | Attacca adapter | AT-035..044 | L4 |
| R-OPS-01 | Operator lifecycle never requires store edits or broad deletion. | operator tooling | OPS-003..028 | host/L1/L3 |
| R-OSS-01 | Public claims are independently repeatable. | docs/release | UX-001..006 | external/L3 |

## Plan completeness mapping

| Dimension | Covered by |
|---|---|
| user guarantee/negative guarantee | every component plan; this matrix |
| current inventory | runnerd gap analysis; execution roadmap R0 |
| state owners | Attacca adapter identity/state tables; durable state plan |
| create/update/delete lifecycle | descriptor, relay, adapter, operator plans |
| existing instance/backfill | durable migrations; rollout existing-instance policy |
| cross-instance migration | rollout policy explicitly excludes live Remuda host migration |
| concurrency/races | master strategy and GR/DS/AT race cases |
| provider/broker boundary | descriptor and Attacca stop/credential ordering |
| no-work/default cost | CF capability rejection, AT disabled/shadow cases |
| attachment/result delivery | relay stream, physical workspace, AT result cases |
| observability/readback | protocol evolution, adapter readback, operator status |
| failure recovery | DS crash, GR loss, PT injection, AT restart, OPS interruption cases |
| rollout/rollback | Attacca rollout and operator preview |
| live canary | physical and Attacca rollout plans |
| test/security/quotas | master strategy and test catalog |
| docs/community | adoption execution |
| implementation sequence | execution roadmap and work breakdown |
| open decisions | decision register |

## Closeout procedure

When a requirement closes:

1. mark the implementation task and exact case IDs green;
2. link the current receipt at the required layer;
3. update the main guarantee ledger status without overstating lower-layer evidence;
4. update limitations/README claims;
5. run a controlled negative for every `Guard=yes` load-bearing case;
6. record candidate and corpus/image/adapter identities;
7. leave unsupported profiles and deferred capabilities explicit.

No row closes from prose review alone.
