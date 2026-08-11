# Receipt: CF-02 decode-only conformance driver L0 slice

- Date: 2026-08-11
- Scope: `remuda-conformance decode-only [CONFORMANCE_ROOT]` is a public corpus validator. It
  reads the manifest, rejects unsupported versions and unsafe relative paths, verifies SHA-256
  pins, verifies any exact request frame, and performs declared typed request/response validation.
- Commands/results:
  - `cargo test -p remuda-conformance --no-fail-fast` passed (1 test).
  - `cargo run -p remuda-conformance -- decode-only` passed (`6 fixtures passed`).
  - `cargo clippy --workspace --all-targets -- -D warnings` passed.
  - `cargo test --workspace --no-fail-fast` passed (203 tests across 25 suites).
- Evidence: the driver validates every manifest fixture without a daemon and returns a bounded
  count only after all checksum, framing, typed parse, and request-ID mismatch validations pass.
- Not covered: process-launched daemon/mock scenarios, lifecycle YAML, attach binary frames,
  external-client invocation, Tart, or physical execution.
