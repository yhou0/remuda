# Receipt: CF-008 mock-daemon process response-loss replay L1 slice

- Date: 2026-08-11
- Scope: the public `start-response-loss` fixture fixes one StartSession attempt/key and demands a
  same-session replay. The daemon-process runner writes the first request, shuts down and drops the
  client without reading its response, then replays the exact immutable request.
- Commands/results:
  - `cargo test -p remuda-conformance --no-fail-fast` passed (6 tests across 3 suites).
  - `cargo run -p remuda-conformance -- decode-only` passed (`17 fixtures passed`).
  - `cargo run -p remuda-conformance -- mock-daemon-process target/debug/remudad` passed (3
    scenarios).
  - `cargo clippy -p remuda-conformance --all-targets -- -D warnings` passed.
  - `cargo test --workspace --no-fail-fast` passed (216 tests across 29 suites).
- Evidence: replay returns a successful session ID after the first response is abandoned; public
  `PS` contains that exact ID and exactly one session. No response text is used for correlation.
- Not covered: daemon crash/restart between lost response and replay, attach transport loss, Tart,
  physical guest image, or independent-client evidence.
