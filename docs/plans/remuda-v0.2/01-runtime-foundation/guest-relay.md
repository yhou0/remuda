# Guest single-workload relay plan

Status: active — GR-01 implemented at L0; local fixture behavior and fixed host/fake-Tart attach
admission are at L2; production relay, reconciliation, and physical failure-retry cleanup remain planned

## User guarantee

One Remuda session launches at most one guest workload. Client detach, client reconnect, or host
daemon restart reconnects to that same process and byte stream; it never creates a second child.

The relay is transport infrastructure. It does not interpret Codex JSON-RPC, approvals, turns,
heartbeats, or task completion.

## Relay state machine

```text
Absent
  -> Bootstrapping
  -> StartingChild
  -> Ready
  -> Attached <-> Ready
  -> Stopping
  -> Stopped

Bootstrapping | StartingChild | Ready | Attached -> Failed
```

Rules:

- `Bootstrapping` is entered only after a valid private descriptor;
- the session/attempt tuple plus immutable descriptor relay identity has one owner-only directory and one endpoint;
- `StartingChild` may create exactly one child PID/process group;
- a second bootstrap for the same exact identity returns existing state and never launches;
- a bootstrap with conflicting attempt/workload returns conflict;
- client detach returns `Attached -> Ready` while the child remains alive;
- workload exit makes the relay terminal and retains bounded exit status;
- stop is idempotent and removes child, socket, private files, and directory only after absence proof.

## Stable endpoint

Recommended guest layout:

```text
/private/var/run/remuda/<session-id>/
  relay.sock        mode 0600
  descriptor.json   mode 0600, removed after accepted launch if no longer required
  bootstrap         mode 0600, removed at the earliest safe lifecycle point
  state.json        mode 0600, non-secret bounded relay state
```

The guest path is image-owned, never host-workspace-owned. Names are derived through a confined
identifier encoder; symlinks and pre-existing directories with wrong ownership/mode fail closed.

## Attach protocol

Each host attach invokes `/usr/local/libexec/remuda-relay attach` and sends one 4-byte
big-endian-length-prefixed canonical JSON frame (at most 4,096 bytes) containing session ID,
attempt ID, and the session-scoped raw bearer only over the provider-private stream.
The relay verifies it against the non-secret SHA-256 verifier delivered in the bootstrap descriptor;
neither the raw bearer nor an equivalent proof is durable. The relay returns:

```text
REMUDA_RELAY_ATTACHED v1 <session-id> <attempt-id>\n
```

Only after exact acknowledgement does the provider bridge opaque bytes. The acknowledgement is
consumed and never reaches the workload or caller.

The first supported relay provides sequential attachment. Concurrent second attachment returns a
typed busy result; multi-observer broadcast and terminal multiplexing are deferred.

## Stream semantics

- input and output preserve byte order and content;
- zero-length public attach frame half-closes only the caller direction defined by the v2 protocol;
- caller disconnect does not close the child unless explicit cancellation/stop policy says so;
- workload stdout buffering is bounded; a disconnected slow consumer cannot create unbounded guest
  memory use;
- the relay defines an explicit bounded retained-output policy or returns data-loss evidence after a
  detach gap; it must not silently claim byte-perfect replay it cannot provide;
- healthy silence has no semantic idle timeout by default;
- child exit status and bounded stderr diagnostic are inspectable without exposing private bytes.

## Restart reconciliation

After daemon restart:

1. load the durable session and immutable relay identity;
2. inspect Tart VM existence;
3. invoke the relay inspect entrypoint without starting a child;
4. require exact session/attempt/workload fingerprint evidence;
5. retain Running only when child and endpoint are alive;
6. expose a new attach capability and reconnect;
7. otherwise enter Stopping/Failed and compensate; never launch a replacement under the same
   attempt.

## Security boundaries

- relay runs as a dedicated non-admin guest user when the image permits;
- per-session paths reject symlinks and ownership/mode mismatch;
- bootstrap and raw attach capabilities are redacted and time/attempt scoped; only the attach
  verifier enters the private descriptor;
- workload cannot ask the relay to start arbitrary additional commands;
- public attach data cannot be parsed as a relay control frame after acknowledgement;
- resource limits cover frame size, retained output, child count, descriptor count, and shutdown
  deadline.

## Failure and compensation

| Failure | Durable result | Cleanup |
|---|---|---|
| duplicate identical bootstrap | existing relay state | no new child |
| conflicting bootstrap | author-actionable conflict | preserve original; no new child |
| child early exit | terminal workload failure | remove private bootstrap; preserve bounded exit evidence |
| attach identity mismatch | attach failure | keep or stop original according to security policy; expose no bytes |
| relay absent while VM alive | workload transport lost | stop VM; new attempt required |
| relay stop timeout | Stopping | retain capacity and retry cleanup |
| daemon dies while attached | relay remains Ready/Attached with bounded detach handling | next daemon inspects/reattaches |
| VM externally deleted | terminal provider loss | no replacement workload |

## Implementation slices

1. relay protocol/state model and pure transition tests. **Implemented at L0:**
   [ADR 0004](../../../adr/0004-guest-relay-single-workload-state-machine.md) and
   `GuestRelayPhase` define every allowed transition and reject every undeclared edge.
2. local Unix-socket relay fixture with deterministic child. **Implemented at L2:** one
   owner-private root/socket and one directly spawned declared argv are retained per session;
   identical bootstrap returns the original PID and conflicting identity is rejected. Its
   no-side-effect inspection now returns the exact session, attempt, relay identity, and phase
   derived from that accepted descriptor. An observed child exit enters `Failed` and rejects both
   a later attachment and an in-place rebootstrap for the immutable descriptor.
3. provider fake-executable composition. **Implemented at host/fake-Tart L2 for attach admission:**
   declared attachment executes only the fixed relay `attach` entrypoint, sends the bounded private
   proof, requires its exact acknowledgement before exposing a byte bridge, and never re-executes
   workload argv. The local fixture separately authenticates the exact session/attempt and raw
   bearer against the bootstrapped descriptor verifier, permits one sequential attachment, returns
   detach to `Ready`, and reuses the original child PID. Persistent relay endpoint composition and
   physical proof remain open.
4. stop and descriptor removal. **Implemented at fixture L2:** stop first marks the
   fixture `Stopping`, retains it on child/private-path failures, then removes the child/socket/
   directory only after absence evidence. An injected private-directory removal failure retains
   `Stopping` through inspection and completes only on a later retry. Descriptor-file removal,
   Tart VM delete retry, and physical cleanup remain open.
5. durable inspect and restart reconciliation. **Started at L1/L2:** the provider contract exposes
   no-side-effect relay inspection evidence (session, attempt, relay identity, and relay phase).
   During restart, a declared `Booting`/`Running` record is retained only when all immutable facts
   match and the relay reports `Ready` or `Attached`; a `Starting` durable launch is promoted to
   `Ready` from that exact evidence. Missing, unsupported, terminal, or mismatched inspection
   evidence compensates the VM instead of relaunching. Tart invokes only the fixed `inspect`
   entrypoint and strictly parses its v1 response in fake-Tart tests. Physical guest inspection,
   stable endpoint reconnection, and Running attach proof remain open.
6. Tart image integration;
7. physical reconnect, loss, and cleanup receipts.

## Required tests

GR-001 through GR-033 cover state transitions, single launch, identity conflicts, byte integrity,
half-close, detach/reconnect, silence, output bounds, child exit, daemon restart, VM loss, stop retry,
permissions, symlinks, and secret scans.

### Current evidence (2026-08-11)

- L0: `cargo test -p remuda-core relay` covers GR-001/GR-002's declared and undeclared
  transitions. See the [state-model receipt](../../../evaluation-receipts/2026-08-11-gr01-relay-state-l0.md).
- L2: `cargo test -p remudad local_relay` covers the single-child fixture, exact duplicate and
  conflict outcomes, no-side-effect inspection, terminal child-exit refusal, owner-only
  directory/socket modes, and root-path refusal. See the
  [local-fixture receipt](../../../evaluation-receipts/2026-08-11-gr02-local-relay-l2.md).
- L2: the same fixture covers exact-attempt attachment, busy rejection, detach, and reconnect to
  the original PID plus binary `cat` echo across reconnect. It rejects a wrong private bearer
  without consuming the sequential attachment slot; see the
  [attachment-ownership receipt](../../../evaluation-receipts/2026-08-11-gr03-attachment-ownership-l2.md).
- L2 host/fake-Tart: `cargo test -p remudad relay_attach` and `tart::tests` cover canonical bounded
  private proof delivery, exact acknowledgement gating, identity mismatch refusal, byte bridging,
  and fixed-entrypoint argv; see the [private attach receipt](../../../evaluation-receipts/2026-08-11-gr03-private-relay-attach-l2.md).
- L1/L2 relay inspection: the local fixture returns exact descriptor-derived inspection evidence
  without starting another child; matching declared provider evidence promotes a durable `starting`
  launch without another create, while a mismatched attempt is compensated. Tart uses only fixed
  `remuda-relay inspect` argv and rejects malformed/unknown-phase responses; see the
  [inspection receipt](../../../evaluation-receipts/2026-08-11-gr04-relay-inspection-l2.md).
- L2: normal and repeated `stop` remove the child/socket/private directory; an injected
  private-directory removal failure retains `Stopping` until retry completes. Tart VM delete retry
  and physical cleanup proof remain open.
- Not yet claimed: production guest inspection, a production guest relay, attachment bridge byte
  integrity across a persistent endpoint, daemon restart reattachment, symlink/owner mutation detection, bounded
  output, Tart VM cleanup retry, or physical behavior.

## Acceptance gate

- process-count evidence proves one child before and after every reconnect;
- daemon restart reattaches without relaunch;
- the implementation states its detach-gap output guarantee and tests it honestly;
- wrong/conflicting identities expose zero workload bytes;
- repeated stop removes relay endpoint, child, private state, VM, and capacity slot.
