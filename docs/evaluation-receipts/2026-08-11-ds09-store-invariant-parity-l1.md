# Receipt: DS-009 store invariant parity L1 slice

- Date: 2026-08-11
- Scope: `MemoryStore` now enforces the same immutable attempt/idempotency/fingerprint/workspace/
  durable-launch rules as `FileSessionStore`. Daemon tests therefore cannot accept an identity
  mutation that the persistent runtime would reject.
- Commands/results:
  - `cargo test -p remudad memory_store_enforces` passed.
  - `cargo clippy -p remudad --all-targets -- -D warnings` passed.
  - `cargo test --workspace` passed (166 tests across 21 suites).
- Not covered: a public exact lookup API, multi-process coordination, crash injection, restart
  reconciliation, or physical evidence.
