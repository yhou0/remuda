# Receipt: CF-01 mock-daemon author-actionable L1 slice

- Date: 2026-08-11
- Scope: `remuda-conformance mock-daemon` validates the public corpus and sends two negotiated
  StartSession calls through the real UDS handler. They reuse the scenario's immutable idempotency
  key but use distinct attempt IDs.
- Commands/results:
  - `cargo test -p remuda-conformance --no-fail-fast` passed (5 tests across 3 suites).
  - `cargo run -p remuda-conformance -- mock-daemon` passed (2 scenarios).
  - `cargo clippy -p remuda-conformance --all-targets -- -D warnings` passed.
  - `cargo test --workspace --no-fail-fast` passed (215 tests across 29 suites).
- Evidence: the first request is accepted. The second parses as `ok:false`, `operation:
  StartSession`, `class: author_actionable`, `code: idempotency_conflict`, and non-retryable;
  `MockProvider::create_calls()` remains exactly one.
- Not covered: daemon process spawning, response-loss/replay after restart, attach/reconnect, Tart,
  or the remaining decision scenarios.
