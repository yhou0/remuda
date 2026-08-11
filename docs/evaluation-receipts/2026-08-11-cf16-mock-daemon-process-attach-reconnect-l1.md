# Receipt: CF-016 mock-daemon process attach reconnect L1 slice

- Date: 2026-08-11
- Scope: the public `attach-reconnect` fixture fixes a same-session reconnect and zero-frame
  half-close. The runner uses session/attempt/token only from the live StartSession response.
- Commands/results:
  - `cargo test -p remuda-conformance --no-fail-fast` passed (10 tests across 3 suites).
  - `cargo run -p remuda-conformance -- decode-only` passed (`21 fixtures passed`).
  - `cargo run -p remuda-conformance -- mock-daemon-process target/debug/remudad` passed (7
    scenarios).
  - `cargo clippy -p remuda-conformance --all-targets -- -D warnings` passed.
  - `cargo test --workspace --no-fail-fast` passed (220 tests across 29 suites).
- Evidence: AttachSession succeeds twice with the same live session/attempt/token; both stream
  closures exchange zero frames then EOF; public `PS` reports exactly one session with the original
  ID. Tokens do not enter the public corpus or receipt evidence.
- Not covered: persistent guest relay endpoint reconnection, Tart attachment, physical guest image,
  and independent-client evidence.
