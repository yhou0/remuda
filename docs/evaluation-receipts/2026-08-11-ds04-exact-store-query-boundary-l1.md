# Receipt: DS-04 exact store-query boundary L1 slice

- Date: 2026-08-11
- Scope: `SessionStore` exposes exact session, attempt, and idempotency queries. The daemon uses
  the idempotency query for replay/conflict before capacity enumeration and uses the session query
  for stop, attach, and workspace authority operations. File and memory stores override native
  session-ID lookup; compatibility stores retain correct default queries.
- Commands/results:
  - `cargo test -p remudad memory_store_enforces` passed.
  - `cargo test -p remudad workspace` passed (9 focused tests).
  - `cargo test -p remudad` passed (112 tests across 15 suites).
  - `cargo clippy -p remudad --all-targets -- -D warnings` passed.
  - `cargo test --workspace` passed (166 tests across 21 suites).
- Not covered: an on-disk attempt/idempotency index, public pagination/filtering, cross-process
  coordination, restart reconstruction, or physical provider evidence.
