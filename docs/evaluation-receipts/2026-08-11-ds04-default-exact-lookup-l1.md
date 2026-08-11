# Receipt: DS-04 default exact lookup L1 slice

- Date: 2026-08-11
- Scope: the `SessionStore` default `get`, `get_by_attempt`, and `get_by_idempotency` operations
  now return typed ambiguity errors if a compatibility store exposes more than one matching record.
  The daemon therefore cannot accidentally select an arbitrary identity while a custom store is
  being brought up or migrated.
- Commands/results:
  - `cargo test -p remudad store --no-fail-fast` passed (22 focused tests).
  - `cargo clippy --workspace --all-targets -- -D warnings` passed.
- Evidence: a lookup-only compatibility store intentionally returns duplicate identical records;
  each of the three default exact operations returns its distinct safe ambiguity error.
- Not covered: a persisted attempt/idempotency index, bounded public lookup/pagination, concurrent
  external writers, or daemon-restart recovery.
