# Receipt: CF-019 mock-daemon capacity scenario L1 slice

- Date: 2026-08-11
- Scope: `remuda-conformance mock-daemon` first validates the public corpus, then invokes the real
  `remudad` UDS handler over socket pairs with a one-slot `MockProvider` and `MemoryStore`.
- Commands/results:
  - `cargo test -p remudad --lib capacity_busy_has_a_stable_operation_error_code` passed.
  - `cargo test -p remuda-conformance --no-fail-fast` passed (4 tests across 3 suites).
  - `cargo run -p remuda-conformance -- mock-daemon` passed.
  - `cargo clippy -p remudad -p remuda-conformance --all-targets -- -D warnings` passed.
  - `cargo test --workspace --no-fail-fast` passed (214 tests across 29 suites).
- Evidence: first StartSession is accepted; the second parses as `ok:false`, `operation:
  StartSession`, `class/code: capacity_busy`, non-retryable, and `MockProvider::create_calls()` is
  exactly one. The daemon now maps `FailureClass::CapacityBusy` to the stable `capacity_busy` code.
- Not covered: spawning the daemon process, response loss/replay, attach/reconnect, the six other
  decision scenarios, Tart/provider effects, or an independent client.
