# Receipt: Phase 1 Mock authenticated AttachSession

- Date (UTC): 2026-08-02T22:27:03Z
- Scope: L0/L1 Mock-provider attach transport over the public `remudad` Unix socket.
- Build state: `feature/phase1-workspace-control-plane` after `b11b6bc`, with Phase 1 and
  Phase 2A work still uncommitted at the time of this receipt.
- Protocol: v2.0, Hello-first; `AttachSession` is advertised alongside the existing v2 operations.
- Build artifact digests: `remudad` `sha256:37e584222e109cf17dc2f4c7b17cd987115e4ab40c902092881e03ed68863905`;
  `remuda` `sha256:077760cf9835937f49f73234297fc1cc4f8fec875cb10d60254c8261129f6f57`.

## Implemented contract

- `StartSession` generates one 256-bit operating-system-CSPRNG bearer credential. The raw value is
  emitted only in that first successful start response and is removed from the daemon memory cache
  once emitted.
- `sessions.v4` stores a SHA-256 verifier, never the raw credential. v1, v2, and v3 stores migrate
  atomically to v4 with owner-only file permissions.
- `AttachSession` requires exact session ID, immutable attempt ID, and a verifier match before the
  Mock provider is touched. The returned producer attempt must match before the daemon bridges any
  workload byte.
- After producer proof, the durable state advances through `GuestReady`, `Attaching`, `Attached`,
  and `Running`. A clean zero-frame half-close preserves `Running` and permits reconnect with the
  original credential. Explicit `StopSession` remains the reclamation operation.
- Attach payloads are bounded to 64 KiB. Malformed/oversized frames, unexpected closure, or a
  producer mismatch use terminal cleanup; the bridge also configures a 30-second idle timeout.
- Inspect, stop, replay-start, provider state, and durable records do not expose the raw credential.

## Executed evidence

```text
rtk proxy cargo test --workspace
```

Result: 102 tests passed, including:

- L0 token-shape, redaction, SHA-256 verifier, and start-response disclosure tests.
- L1 public-daemon `start → attach → echo → clean detach → reconnect → explicit stop` flow.
- L1 wrong-credential rejection with the session left booting for the valid caller.
- L1 oversized attach-frame rejection followed by durable terminal cleanup.
- L0 wrong-producer acknowledgement cleanup, early-provider-close rejection, and injected
  idle-timeout rejection.
- Existing v1-to-v4 daemon migration, Tart fake-boundary, CLI, handshake, workspace, and lifecycle suites.

## Explicitly not claimed

No physical Tart VM, guest workload, guest readiness, VM workspace mount, or Tart attach transport
was exercised. There is no interactive CLI attach command and no public-subprocess
stop-during-attach or restart-during-attach scenario in this slice. Bootstrap-secret delivery is
also unchanged. Those remain Phase 1 fault-matrix / Phase 2B+ work and require their own evidence.

This is a historical v4 attach receipt. The later Mock bootstrap follow-up moves the durable store
to v5 and is recorded separately in
[`2026-08-02-phase1-mock-bootstrap.md`](2026-08-02-phase1-mock-bootstrap.md); it does not turn
this Mock attach evidence into a physical Tart claim.
