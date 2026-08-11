# Receipt: CF-02 process-scenario state permissions L1 slice

- Date: 2026-08-11
- Scope: process-backed conformance runs create a short unique `/tmp/rcp-*` directory before
  launching the daemon. The directory carries state and UDS socket only for that run.
- Commands/results:
  - `cargo test -p remuda-conformance --no-fail-fast` passed (11 tests across 3 suites).
  - `cargo run -p remuda-conformance -- mock-daemon-process target/debug/remudad` passed (7
    scenarios).
  - `cargo clippy -p remuda-conformance --all-targets -- -D warnings` passed.
  - `cargo test --workspace --no-fail-fast` passed (221 tests across 29 suites).
- Evidence: the direct test reads the created directory's mode and requires `0700`; cleanup removes
  only the exact directory returned by the creator. The running scenario suite confirms this
  restriction does not prevent daemon state/socket operation.
- Not covered: multi-user adversarial filesystem testing, physical provider state, or Tart image
  execution.
