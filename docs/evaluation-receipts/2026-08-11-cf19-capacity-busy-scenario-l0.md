# Receipt: CF-019 capacity-busy decision scenario L0 slice

- Date: 2026-08-11
- Scope: a public scenario fixture makes the capacity decision executable without a daemon: the
  selected StartSession key receives `capacity_busy`, performs zero additional provider creates,
  requires `wait_or_requeue`, and forbids `fallback_provider`.
- Commands/results:
  - `cargo test -p remuda-conformance --no-fail-fast` passed (3 tests across 3 suites).
  - `cargo run -p remuda-conformance -- decode-only` passed (`9 fixtures passed`).
  - `cargo clippy -p remuda-conformance --all-targets -- -D warnings` passed.
  - `cargo test --workspace --no-fail-fast` passed (211 tests across 28 suites).
- Evidence: `scenarios/capacity-busy.json` SHA-256 is
  `92e73ce9b36967c0380cd8f1b3d518dd9306134c2b705b9e5d864a2ac05be12c`; the decoder rejects a
  mutation to `provider_creates: 1` rather than treating it as a valid capacity outcome.
- Not covered: mock-daemon execution, response-loss/replay, attach/reconnect, physical provider
  effects, and independent-client evidence.
