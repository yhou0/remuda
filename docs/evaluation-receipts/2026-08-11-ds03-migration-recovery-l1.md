# Receipt: DS-03 migration recovery L1 slice

- Date: 2026-08-11
- Scope: v6 store replacement syncs the temporary file, renames it atomically, then syncs the
  parent directory. A leftover `sessions.v6.tmp` is not treated as committed state: reopening
  with a v5 source rewrites it. If `sessions.v6` exists, it is authoritative and a stale v5
  source is not decoded.
- Commands/results:
  - `cargo test -p remudad store::file` passed (15 store tests).
  - `cargo clippy -p remudad --all-targets -- -D warnings` passed.
  - `cargo test --workspace` passed (162 tests across 21 suites).
- Not covered: injected temporary-file, rename, or directory-sync errors; a versioned
  transitional v5 workload record; provider restart reconciliation; or physical evidence.
