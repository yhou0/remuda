# Receipt: CF-010 mock-daemon process restart L1 slice

- Date: 2026-08-11
- Scope: the public `daemon-restart` fixture fixes an immutable StartSession attempt/key and
  requires the restarted daemon to return the same session with no duplicate public record.
- Commands/results:
  - `cargo test -p remuda-conformance --no-fail-fast` passed (7 tests across 3 suites).
  - `cargo run -p remuda-conformance -- decode-only` passed (`18 fixtures passed`).
  - `cargo run -p remuda-conformance -- mock-daemon-process target/debug/remudad` passed (4
    scenarios).
  - `cargo clippy -p remuda-conformance --all-targets -- -D warnings` passed.
  - `cargo test --workspace --no-fail-fast` passed (217 tests across 29 suites).
- Evidence: the runner reaps the first mock daemon, removes only its old UDS socket, preserves the
  same private state directory, starts a second daemon, and receives the original session ID on
  replay. Public `PS` returns exactly one record with that ID.
- Not covered: provider/relay reconstruction after a physical host restart, attach persistence,
  stop-response loss, Tart, physical guest image, or independent-client evidence.
