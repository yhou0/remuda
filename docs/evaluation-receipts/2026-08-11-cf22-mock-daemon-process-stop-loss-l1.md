# Receipt: CF-022 mock-daemon process Stop response-loss L1 slice

- Date: 2026-08-11
- Scope: the public `stop-response-loss` fixture requires an idempotent terminal Stop replay. The
  daemon-process runner starts one session, deliberately abandons the first Stop response, then
  replays Stop against the same session ID.
- Commands/results:
  - `cargo test -p remuda-conformance --no-fail-fast` passed (8 tests across 3 suites).
  - `cargo run -p remuda-conformance -- decode-only` passed (`19 fixtures passed`).
  - `cargo run -p remuda-conformance -- mock-daemon-process target/debug/remudad` passed (5
    scenarios).
  - `cargo clippy -p remuda-conformance --all-targets -- -D warnings` passed.
  - `cargo test --workspace --no-fail-fast` passed (218 tests across 29 suites).
- Evidence: replay parses as `ok:true` and `phase: destroyed`; public `PS` includes the same
  session ID exactly once. The initial response body is not used after it is deliberately abandoned.
- Not covered: attached workload cleanup, provider/relay cleanup failure, Tart, physical guest
  image, or independent-client evidence.
