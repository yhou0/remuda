# Receipt: DS-009 session identity integrity L1 slice

- Date: 2026-08-11
- Scope: decoding v6 (and migrating legacy sources) rejects duplicate session IDs, attempt IDs,
  or idempotency keys rather than letting a map overwrite a record. `FileSessionStore::save`
  preserves immutable attempt, idempotency, request fingerprint, workspace authority, and durable
  launch facts.
- Commands/results:
  - `cargo test -p remudad store::file` passed (18 store tests).
  - `cargo test -p remudad` passed (111 tests across 15 suites).
  - `cargo clippy -p remudad --all-targets -- -D warnings` passed.
  - `cargo test --workspace` passed (165 tests across 21 suites).
- Not covered: a bounded public exact-lookup API/index, concurrent multi-process writers, crash
  injection, provider restart reconstruction, or physical evidence.
