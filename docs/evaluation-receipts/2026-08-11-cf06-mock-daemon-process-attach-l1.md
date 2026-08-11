# Receipt: CF-006 mock-daemon process binary attach L1 slice

- Date: 2026-08-11
- Scope: the public `attach-echo` fixture contains the non-secret bytes
  `binary\0echo\xff` and requires byte-identical echo plus zero-frame half-close. The runner gets
  session/attempt/token only from its live StartSession response and never persists the token.
- Commands/results:
  - `cargo test -p remuda-conformance --no-fail-fast` passed (9 tests across 3 suites).
  - `cargo run -p remuda-conformance -- decode-only` passed (`20 fixtures passed`).
  - `cargo run -p remuda-conformance -- mock-daemon-process target/debug/remudad` passed (6
    scenarios).
  - `cargo clippy -p remuda-conformance --all-targets -- -D warnings` passed.
  - `cargo test --workspace --no-fail-fast` passed (219 tests across 29 suites).
- Evidence: negotiated AttachSession reaches `running`; payload bytes including NUL and `0xFF` are
  exactly echoed; caller zero frame receives zero frame then EOF. No bearer token occurs in fixture,
  receipt evidence, or diagnostic output.
- Not covered: attach reconnect using the same credential, actual guest relay byte bridge, Tart,
  physical guest image, or independent-client evidence.
