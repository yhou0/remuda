# Receipt: LD-05 Tart fixed-relay bootstrap L2 slice

- Date: 2026-08-11
- Scope: for a declared workload, `TartProvider::create` waits for guest-agent readiness then runs
  only `/usr/local/libexec/remuda-relay bootstrap` under `tart exec -i`. It writes the private
  descriptor through stdin, closes the writer, requires exact `REMUDA_RELAY_READY` identity, and
  retains a child handle only for cleanup. The daemon persists `starting` before provider create
  and records `ready` only when `CreatedSession.relay_ready` is true.
- Commands/results:
  - `cargo test -p remudad declared_workload` passed (7 focused tests).
  - `cargo test -p remudad relay_acknowledgement` passed.
  - `cargo test -p remudad` passed (116 tests across 15 suites).
  - `cargo clippy --workspace --all-targets -- -D warnings` passed.
  - `cargo test --workspace` passed (171 tests across 21 suites).
- Not covered: physical relay/image behavior, a stable relay endpoint for attachment, relay
  inspection/restart reconciliation, fault-injected cleanup, or client reconnect semantics.
