# ADR 0004: One guest relay owns one workload state machine

- Status: accepted for GR-01 implementation
- Date: 2026-08-11
- Decision owners: Remuda runtime maintainers

## Context

The existing Tart path launches the declared workload with `tart exec` during attachment. That
cannot support a reconnect or daemon restart without a second process, and no host-side process
map can prove guest reality after a daemon loss.

## Decision

Each immutable `(session_id, attempt_id)` has one trusted guest relay and one state machine:

```text
Absent -> Bootstrapping -> StartingChild -> Ready <-> Attached -> Stopping -> Stopped
                                               \-> Failed
```

`StartingChild` is the only state allowed to create a child process group. `Attached -> Ready` is a
detach, not a restart. `Stopped` and `Failed` are terminal. A stop may begin while bootstrapping,
starting, ready, or attached so cleanup remains explicit and retryable.

The relay endpoint is a guest Unix socket in an owner-private session directory. Its concrete
permission, process-supervision, and inspection implementation follow in GR-02 through GR-05;
this ADR and the pure transition model authorize no Tart behavior change yet.

## Consequences

The daemon owns durable session lifecycle and capacity; the relay owns only child/endpoint truth.
Reconciliation must inspect the existing relay and cannot recreate it under the same attempt.
The prior per-attach Tart workload invocation is transitional compatibility behavior and is not a
v0.2 reconnect implementation.

## Alternatives rejected

- Start a workload for every attach: violates at-most-one child and makes reconnect a restart.
- Keep child truth only in daemon memory: loses authority on daemon restart.
- Use TCP as the first guest endpoint: adds network exposure and identity policy before Unix-socket
  permissions and reconnect behavior are proven.
