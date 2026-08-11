# Receipt: DS-03 v5 declared-workload migration fail-closed L1 slice

- Date: 2026-08-11
- Scope: an old `sessions.v5` record may retain a request fingerprint that names a workload but
  has no durable argv, descriptor, relay identity, or version fields. The v5 decoder detects that
  condition only to reject migration; it never parses the argv from fingerprint text and never
  converts the record to legacy `/bin/cat` semantics.
- Commands/results:
  - `cargo test -p remudad store::file` passed (13 store tests).
  - `cargo clippy -p remudad --all-targets -- -D warnings` passed.
  - `cargo test --workspace` passed (160 tests across 21 suites).
- Not covered: a future explicitly versioned transitional v5 record, frozen external fixture
  checksums, interrupted rename/fsync cases, restart reconciliation, or provider reconstruction.
