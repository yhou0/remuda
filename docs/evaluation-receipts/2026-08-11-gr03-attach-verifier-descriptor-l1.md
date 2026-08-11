# Receipt: GR-03 private attach-verifier descriptor L1 slice

- Date: 2026-08-11
- Scope: daemon admission passes only the existing SHA-256 attach-token verifier to provider
  creation. The verifier is included in the closed, private launch descriptor consumed by the
  fixed relay bootstrap. Raw attach bearer bytes are not added to `SessionRecord`, durable launch
  facts, public wire payloads, argv, or environment.
- Commands/results:
  - `cargo test -p remuda-core launch_descriptor` passed (3 focused tests).
  - `cargo test -p remudad launch_descriptor` passed (4 focused tests).
  - `cargo test -p remudad relay_bootstrap` passed (2 focused tests).
  - `cargo test -p remudad` passed (117 tests across 15 suites).
  - `cargo clippy --workspace --all-targets -- -D warnings` passed.
  - `cargo test --workspace` passed (171 tests across 21 suites).
- Not covered: the fixed relay attach entrypoint/frame, guest-side bearer verification,
  concurrent-attach refusal, reconnect semantics, relay inspection, or physical evidence.
