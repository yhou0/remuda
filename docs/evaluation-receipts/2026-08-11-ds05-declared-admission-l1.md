# Receipt: DS-005 declared workload durable admission L1 slice

- Date: 2026-08-11
- Scope: a provider must declare an immutable absolute guest workspace before a requested v0.2
  workload is durably accepted. The Accepted record stores the exact `WorkloadSpec`, descriptor
  and relay protocol versions, deterministic non-secret relay identity, workspace, and
  `not_started` state before `Provider::create`. Legacy requests remain `durable_launch: None`.
- Commands/results:
  - `cargo test -p remudad declared_workload` passed (6 focused tests).
  - `cargo test -p remudad` passed (114 tests across 15 suites).
  - `cargo clippy -p remudad --all-targets -- -D warnings` passed.
  - `cargo test --workspace` passed (168 tests across 21 suites).
- Not covered: descriptor delivery, relay-ready persistence, a durable image field beyond the
  existing immutable request fingerprint, removal of the Tart runtime workload map, restart
  reconciliation, or physical guest evidence.
