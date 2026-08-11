# Receipt: DS-04 immutable attempt admission L1 slice

- Date: 2026-08-11
- Scope: `StartSession` now checks the immutable attempt ID through `SessionStore` before capacity
  or provider work. A matching request replays its durable record; the same attempt with a different
  idempotency key or immutable request fails as author-actionable before a second provider create.
- Commands/results:
  - `cargo test -p remudad reused_attempt --no-fail-fast` passed (1 focused test).
  - `cargo clippy --workspace --all-targets -- -D warnings` passed.
- Evidence: the test admits one request, retries its exact attempt with a different idempotency key,
  observes a typed rejection, one provider create call, and the original single durable record.
- Not covered: persisted attempt/idempotency indexes, public lookup/pagination, multi-process store
  coordination, or daemon-restart reconciliation.
