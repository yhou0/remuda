# Receipt: CF-019 mock-daemon process capacity L1 slice

- Date: 2026-08-11
- Scope: `remuda-conformance mock-daemon-process target/debug/remudad` validates the public corpus,
  then starts a separate `remudad serve --provider mock --max-sessions 1` process.
- Commands/results:
  - `cargo build -p remudad` passed.
  - `cargo run -p remuda-conformance -- mock-daemon-process target/debug/remudad` passed.
  - `cargo test -p remuda-conformance --no-fail-fast` passed (5 tests across 3 suites).
  - `cargo clippy -p remuda-conformance --all-targets -- -D warnings` passed.
  - `cargo test --workspace --no-fail-fast` passed (215 tests across 29 suites).
- Evidence: public Hello negotiation succeeds; first StartSession succeeds; second parses as typed,
  non-retryable `capacity_busy`; public `PS` reports exactly one session. The runner places its
  socket/state only under a unique short owner-only (`0700`) `/tmp/rcp-*` directory and reaps the
  child before removing that exact directory.
- Not covered: daemon-process immutable replay, response-loss/restart, attach/reconnect, Tart,
  physical guest image, and independent-client evidence.
