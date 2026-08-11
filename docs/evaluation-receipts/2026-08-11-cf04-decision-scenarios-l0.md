# Receipt: CF-04 decision scenarios L0 slice

- Date: 2026-08-11
- Scope: the public corpus gives each of the seven existing decision classes one closed JSON
  scenario with an exact control operation/key, zero additional provider creates, and matching
  required/forbidden consumer behavior.
- Commands/results:
  - `cargo test -p remuda-conformance --no-fail-fast` passed (3 tests across 3 suites).
  - `cargo run -p remuda-conformance -- decode-only` passed (`15 fixtures passed`).
  - `cargo clippy -p remuda-conformance --all-targets -- -D warnings` passed.
  - `cargo test --workspace --no-fail-fast` passed (211 tests across 28 suites).
- Evidence: all seven scenario files are SHA-256 pinned in the public manifest. The decoder
  cross-checks scenario class/actions against the fixed decision mapping, requires the class's
  declared control operation and idempotency key, and rejects any nonzero `provider_creates`.
- Boundaries: these are language-neutral L0 contracts, not mock-daemon or physical provider
  results.
