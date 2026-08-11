# Public protocol conformance kit plan

Status: started — BASE-03/CF-01 L0 wire corpus, CF-02 daemon-process lifecycle slices, and the
CF-03 typed Hello identity slice are implemented; physical and independent-client evidence remain
open

## Goal

Let a non-Rust consumer prove that it implements the supported Remuda protocol and lifecycle
decisions without depending on private crates or duplicating daemon ownership.

## Deliverables

```text
conformance/
  manifest.json
  wire/
    requests/
    responses/
    malformed/
  scenarios/
    start-replay.yaml
    response-loss.yaml
    attach-reconnect.yaml
    capacity-busy.yaml
    stop-response-loss.yaml
    daemon-restart.yaml
  expected/
    decisions.json
  README.md
```

The process-level driver may live under a small test-tool crate or script, but it must launch the
published daemon binary and communicate only over its UDS. Its fixture format remains language-
neutral. The L0 `remuda-conformance decode-only` command validates the checked-in manifest and
fixtures without a daemon. Its `mock-daemon` mode executes two admission scenarios through the
real UDS connection handler in-process; `mock-daemon-process <REMUDAD_BIN>` now separately launches
the daemon binary for capacity, immutable replay, Start/Stop response-loss replay, daemon
restart/replay, binary attach echo/half-close, and attach reconnect. Guest relay/Tart attach proof
remains the next boundary. Its short per-run `/tmp/rcp-*` state/socket directory is set owner-only
before the daemon starts, has direct `0700` and Darwin-UDS-length tests, and only that exact
directory is removed after the child is reaped.

## Current L0 evidence (2026-08-11)

`conformance/manifest.json` pins canonical v2 Hello and declared-workload StartSession requests,
the exact four-byte length-prefixed Hello request and typed successful Hello identity response
frames (version, limits, operations, and non-secret build identity), typed Doctor capacity-busy
responses, and closed-schema/correlation negatives on both request and response envelopes. It also
pins empty and one-over-limit response frame prefixes. The Rust artifact test checks manifest references, SHA-256
fixture hashes, frame/payload equality, typed request parsing, exact declared argv boundaries,
typed malformed-request rejection, structural response request-ID mismatch, and typed operation
error fields without comparing diagnostic evidence prose.
The public wire crate also exposes closed response-envelope and Hello-identity parsers needed by an
independent client, and the reference Rust client now consumes those parsers for Hello, operation,
and attach responses. `remuda-conformance decode-only` validates the same public assets with manifest version,
path-confinement, checksum, exact-frame, typed-decode, and mismatch checks. This establishes a
public, language-neutral format with two in-process and ten daemon-process lifecycle executions,
including incompatible-Hello rejection before allocation and wrong-token/wrong-attempt attach
rejection before workload bytes;
it does not yet provide physical guest relay/Tart attach evidence or an independent client result.

`expected/decisions.json` now adds the L0 CF-04 decision contract for seven critical outcomes:
author correction, capacity busy, transient-before-side-effects, uncertain-after-side-effects,
terminal workload failure, Stopping, and provider loss. Each entry fixes one required action and
one forbidden action; the decode-only driver rejects schema, order, or semantic drift. It is a
decision fixture, not yet a lifecycle scenario result.

`scenarios/*.json` now gives every published decision mapping one L0 scenario. Each binds a
non-secret exact idempotency label to its class, zero additional provider creates, and the required
and forbidden consumer actions; cleanup and provider-loss cases bind their matching control
operation. The decode-only driver validates each closed schema against the decision mapping;
The capacity-busy and author-actionable replay scenarios are now additionally executed through the
real `remudad` UDS handler and Mock provider: each first StartSession is accepted; capacity returns
the stable `capacity_busy` code; an immutable replay conflict returns `idempotency_conflict`; and
the provider reports exactly one create in each run. The other scenarios remain L0 decode-only
contracts.

## Supported scenario corpus

| Scenario | Client requirement | Daemon invariant |
|---|---|---|
| Hello negotiation | reject unsupported major/capabilities before work | zero side effect |
| identical StartSession replay | resend same immutable request | one session/resource |
| conflicting replay | surface author-actionable conflict | no changed resource |
| lost StartSession response | replay, then exact lookup | original attempt found or explicit absence |
| capacity busy | wait/requeue decision | no extra provider work |
| attach wrong token/identity | surface typed auth/identity failure | zero workload bytes |
| detach/reconnect | reconnect same session/attempt | same workload process |
| healthy silence | retain transport until caller policy | no invented task timeout |
| lost StopSession response | repeat stop/exact inspect | one terminal cleanup plan |
| daemon restart | exact lookup/reconnect or stop | no duplicate workload |
| provider loss | terminal infrastructure result | no transparent replacement |

## Fixture requirements

- canonical UTF-8 JSON and exact four-byte frame bytes where applicable;
- closed-schema positive and negative cases;
- boundary values and one-over-limit values;
- response request-ID mismatch and truncated/extra-frame cases;
- attach binary fixtures including NUL and invalid UTF-8 bytes;
- typed errors compared structurally, never by unstructured evidence prose;
- secrets represented by generated markers and excluded from golden outputs;
- manifest records protocol/capability version and fixture checksum.

## Driver modes

1. `decode-only`: validate a consumer's parser against canonical fixtures.
2. `mock-daemon`: run scenarios against real `remudad --provider mock`; the current L1 slices use
   its real UDS handler in-process for capacity/replay and spawn the daemon binary for capacity.
3. `fake-tart`: run provider-boundary scenarios with a fake executable/relay.
4. `external-client`: invoke a configured client adapter and compare decisions.
5. `physical`: select only scenarios with explicit L3 authorization and prerequisites.

The default mode never requires Tart or Apple hardware.

## Consumer decision contract

The kit tests decisions, not only wire parsing:

| Remuda class/state | Required consumer behavior |
|---|---|
| author-actionable | do not retry unchanged request; surface correction |
| capability-unsatisfiable | do not fall back; park/re-route only through caller policy |
| capacity-busy | wait/requeue without provider side effects |
| transient before side effects | bounded identical retry is allowed |
| uncertain after side effects | reconcile exact attempt before any new start |
| terminal workload failure | record outcome; new work requires new immutable attempt |
| Stopping | retry same cleanup; capacity remains occupied |
| terminal | delivery/outer workspace cleanup may proceed |

## Independent implementation gate

At least one client that does not use `remuda-wire` must:

- pass decode-only fixtures;
- negotiate Hello and verify build/capabilities;
- pass start replay, response loss, attach/reconnect, capacity, stop loss, and restart scenarios;
- demonstrate safe credential handling;
- produce an implementation receipt containing client revision and corpus checksum.

The first implementation is expected to be the Attacca Elixir client.

## Acceptance gate

- fixture checksums are stable and versioned;
- reference Rust client and independent client pass the supported matrix;
- deliberate decoder/decision mutations fail for the intended reason;
- no fixture depends on repository-private state, log prose, or a deterministic daemon-generated
  session ID;
- compatibility policy explains how corpus additions relate to protocol minor/major changes.
