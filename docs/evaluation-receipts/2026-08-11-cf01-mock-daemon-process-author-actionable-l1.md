# Receipt: CF-01 mock-daemon process author-actionable L1 slice

- Date: 2026-08-11
- Scope: `remuda-conformance mock-daemon-process target/debug/remudad` now separately starts a
  mock daemon for the immutable-replay scenario as well as capacity.
- Commands/results:
  - `cargo test -p remuda-conformance --no-fail-fast` passed (5 tests across 3 suites).
  - `cargo run -p remuda-conformance -- mock-daemon-process target/debug/remudad` passed (2
    scenarios).
  - `cargo clippy -p remuda-conformance --all-targets -- -D warnings` passed.
  - `cargo test --workspace --no-fail-fast` passed (215 tests across 29 suites).
- Evidence: first StartSession is accepted; a distinct attempt with the same scenario idempotency
  key is structurally `author_actionable` / `idempotency_conflict` and non-retryable; public `PS`
  returns exactly one session before the runner reaps the daemon.
- Not covered: restart/response-loss, attach/reconnect, Tart, physical guest image, and independent
  client evidence.
