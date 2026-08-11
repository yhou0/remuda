# Receipt: CF-04 typed decision mapping L0 slice

- Date: 2026-08-11
- Scope: `conformance/expected/decisions.json` is a language-neutral, checksum-pinned decision
  contract. It fixes required and forbidden consumer actions for author-actionable, capacity-busy,
  transient-before-side-effects, uncertain-after-side-effects, terminal workload failure, Stopping,
  and provider-loss outcomes.
- Commands/results:
  - `cargo test -p remuda-conformance --no-fail-fast` passed (2 tests).
  - `cargo run -p remuda-conformance -- decode-only` passed (`7 fixtures passed`).
  - `cargo clippy --workspace --all-targets -- -D warnings` passed.
  - `cargo test --workspace --no-fail-fast` passed (205 tests across 25 suites).
- Evidence: the decode-only driver verifies the fixture's SHA-256
  `610c22a358f0cb752c50a392e68f841445295cb163fe40fd33394bce4053dac0`, closed schema, exact
  decision count, and every ordered class/required/forbidden triple.
- Not covered: lifecycle scenario execution, provider-specific classifications, process-level
  client decisions, or independent-client evidence.
