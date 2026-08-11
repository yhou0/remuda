# Decision register

Status: active

## Accepted decisions

| ID | Decision | Rationale | Revisit condition |
|---|---|---|---|
| DEC-001 | Remuda remains a host-local runtime; Attacca owns host selection and retries. | Prevents scheduler and lifecycle ownership from merging. | A separate fleet product is proposed with independent evidence. |
| DEC-002 | One daemon owns one attempt for its entire lifetime. | Prevents runnerd/Remuda dual ownership and unsafe rollback. | Never for live migration; only a future export/import design. |
| DEC-003 | Public workload argv is shell-free and has no general environment map. | Reduces injection and secret surface. | A demonstrated workload requires a typed bounded field. |
| DEC-004 | The first Attacca profile is Tart plus host-mounted workspace. | Avoids importing isolated export/retention before core value is proven. | A selected canary requires isolated export. |
| DEC-005 | Conformance fixtures precede a general SDK. | Keeps the protocol usable across languages without premature maintenance promises. | Two real consumers require the same typed API. |
| DEC-006 | Rollback changes only new dispatch. | A side-effected attempt cannot safely change daemon/host owner. | Never without an explicit migration protocol. |
| DEC-101 | A fixed guest `remuda-relay` consumes one 4-byte length-framed private stdin descriptor, capped at 65,536 payload bytes; later attach uses a separate fixed entrypoint and bounded private bearer frame. | Keeps launch identity and bootstrap data out of public argv/environment, prevents workload re-execution on attach, and gives the guest bounded, unambiguous preludes. | Only after L2/L3 delivery, cleanup, and redaction evidence shows the boundary is inadequate. |
| DEC-103 | A guest Unix-socket relay owns one workload state machine per immutable session/attempt. | Makes detach/reconnect and daemon restart inspection distinct from workload launch. | Only after a physical profile proves a different endpoint is necessary without weakening ownership or confinement. |

## Recommended decisions awaiting implementation proof

| ID | Decision | Alternatives considered | Proof required before acceptance |
|---|---|---|---|
| DEC-102 | Store normalized workload and relay metadata in `sessions.v6`. | fingerprint-only reconstruction; provider-local side database | migration and crash matrix proving one lifecycle SoT |
| DEC-104 | Use identical StartSession replay as primary response-loss recovery and exact lookup as fallback. | list-all and search; deterministic session ID | concurrent replay and bounded lookup tests |
| DEC-105 | Advertise protocol capability IDs plus build artifact digest in Hello/Doctor. | version only; Attacca-specific feature probe | old/new compatibility fixtures and safe diagnostic bounds |

## Open decisions and deadlines

| ID | Must be resolved before | Question | Decision criteria | Owner |
|---|---|---|---|---|
| OPEN-02 | LD-05 | Whether descriptor contains bootstrap bytes or an owner-only reference | no persistence/logging, expiry, revoke ordering, physical delivery feasibility | security + runtime |
| OPEN-03 | GR-02 | Guest relay process supervisor and per-session directory | survives host daemon loss, rejects duplicate launch, cleans terminal state | image/runtime |
| OPEN-04 | GR-03 | Attach transport from host to guest relay | stable across repeated `tart exec`; bounded acknowledgement; no second workload | Tart provider |
| OPEN-05 | DS-01 | Store representation of workload argv | closed encoding, safe migration, bounded size, fingerprint stability | persistence |
| OPEN-06 | CF-03 | Capability naming and compatibility window | provider-neutral, monotonic optional additions, consumer-testable | protocol maintainers |
| OPEN-07 | AT-05 | Minimum broker/AuthBridge coordinates for the first canary | no Remuda credential authority; no broad service-forwarding API | joint security |
| OPEN-08 | OPS-01 | Signing/notarization and distribution identity | reproducible verification and maintainable release ownership | release maintainers |

## Decision workflow

For each open decision:

1. add red tests for the alternatives' load-bearing behavior;
2. record security and recovery consequences;
3. choose the smallest provider-neutral surface that supports the physical fixture;
4. update this register and the relevant ADR in the same change;
5. do not implement downstream tasks against an implicit choice.

## Rejected shortcuts

- pass session/attempt identity in the declared public argv;
- place bootstrap secrets in ordinary environment variables;
- reconstruct workload argv from the fingerprint string;
- start a new `tart exec` workload for every client attach;
- let Attacca search an unbounded session list after response loss;
- route to runnerd or local execution after Remuda has accepted the attempt;
- count a fake executable as a physical guest-image receipt.
