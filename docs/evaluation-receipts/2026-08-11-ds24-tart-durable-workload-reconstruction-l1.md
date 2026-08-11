# Receipt: DS-024 Tart durable workload reconstruction L1 slice

- Date: 2026-08-11
- Scope: `Provider::attach` now receives the durable launch facts owned by the daemon.
  `TartProvider` removed its in-memory `workloads` map and derives declared argv solely from the
  passed `DurableLaunch`. A new Tart provider instance can attach using that launch, and a launch
  whose guest workspace differs from the configured Tart contract is rejected before any command.
- Commands/results:
  - `cargo test -p remudad declared_workload` passed (7 focused tests).
  - `cargo test -p remudad` passed (116 tests across 15 suites).
  - `cargo clippy --workspace --all-targets -- -D warnings` passed.
  - `cargo test --workspace` passed (170 tests across 21 suites).
- Not covered: a relay endpoint, daemon-restart credential recovery, one-child reconnect
  semantics, relay-ready durable state, physical guest evidence, or full reconciliation.
