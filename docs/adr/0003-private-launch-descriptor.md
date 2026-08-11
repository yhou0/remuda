# ADR 0003: Deliver launch identity through a private framed descriptor

- Status: accepted for R1 implementation
- Date: 2026-08-11
- Decision owners: Remuda runtime maintainers

## Context

A v0.2 workload must prove its session and attempt identity before Remuda exposes application
bytes. Passing either identifier in the public workload argv, in an ordinary environment variable,
or through the caller's attach stream would make the identity public, mutable, or ambiguous with
application input. A provider-local memory map also cannot survive the restart and reconciliation
work planned for R2/R3.

## Decision

Tart will invoke the fixed, trusted guest entrypoint
`/usr/local/libexec/remuda-relay bootstrap`. Before any workload stream exists, the provider writes
exactly one private frame to that entrypoint's initial stdin:

```text
4-byte unsigned big-endian payload length | canonical JSON launch descriptor v1
```

The payload limit is exactly 65,536 bytes. The descriptor schema is closed and contains the
non-secret session/attempt/image/workspace/relay facts, including an immutable relay identity, one shell-free `WorkloadSpec`, and an
optional opaque bootstrap payload. The relay validates the descriptor and its expiry, creates only
owner-private session state, starts the workload as an argument vector, and returns a bounded
identity acknowledgement before any application byte is forwarded.

Descriptor and bootstrap values are private implementation data: diagnostics redact them, durable
state never contains bootstrap bytes, and the descriptor is not a public Remuda wire message.
Subsequent attachment invokes the fixed trusted guest entrypoint
`/usr/local/libexec/remuda-relay attach`, never the workload argv. The provider writes one bounded
4-byte-length-prefixed canonical JSON frame containing the session ID, attempt ID, and raw
session-scoped attach bearer over that private stdio transport. The relay compares the bearer to
the descriptor's SHA-256 verifier and must return the exact bounded
`REMUDA_RELAY_ATTACHED v1 <session> <attempt>` acknowledgement before application bytes flow.
The raw bearer is neither durable nor placed in argv, environment, public protocol data, or
diagnostics.

The immutable relay identity is delivered only in this descriptor (not public argv or environment)
and must be echoed by the fixed relay inspection response, so daemon restart can fence inspection
evidence to one accepted durable launch.

## Consequences

The current L2 host/fake-Tart implementation encodes the bootstrap and attach frames, calls the
two fixed entrypoints, and requires the exact acknowledgements before bridging bytes. It does not
yet claim that a production image implements the relay reader, bearer verification, stable socket,
reconnect, or physical delivery. Those remain LD-05/GR work with physical evidence.

The fixed 64 KiB cap makes guest reads bounded and leaves the public control-frame limit
independent. A future descriptor shape requires an explicit compatibility decision rather than an
ignored JSON field.

## Alternatives rejected

- **Identity in declared workload argv:** exposes provider-private launch facts through a public
  command line and permits a workload to substitute identity.
- **Ordinary environment variables:** enlarge the observable process environment and complicate
  redaction and inheritance.
- **An owner-only file written before launch:** can be viable only with a guest-agent path that
  proves permissions, expiry, and cleanup; the stdin descriptor has a smaller initial seam.
- **A new `tart exec` invocation on every attach:** would start additional workloads and cannot
  provide reconnect semantics.

## Exit criteria

R1 closes only after LD-001 through LD-016 demonstrate bounded framing, exact byte separation,
redaction, expiry, replay handling, permission checks, and cleanup at the required fake/physical
layers.
