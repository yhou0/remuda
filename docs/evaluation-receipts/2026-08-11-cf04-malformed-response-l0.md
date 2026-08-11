# Receipt: CF-004 malformed response fixture L0 slice

- Date: 2026-08-11
- Scope: response validation now exposes stable `V2ResponseError` codes, and the public corpus
  pins a successful Hello envelope with one forbidden top-level field.
- Commands/results:
  - `cargo test -p remuda-wire --test conformance_fixtures --no-fail-fast` passed (6 tests).
  - `cargo test -p remuda-conformance --no-fail-fast` passed (5 tests across 3 suites).
  - `cargo run -p remuda-conformance -- decode-only` passed (`16 fixtures passed`).
  - `cargo clippy -p remuda-wire -p remuda-conformance --all-targets -- -D warnings` passed.
  - `cargo test --workspace --no-fail-fast` passed (215 tests across 29 suites).
- Evidence: `hello-response-unknown-field.json` SHA-256 is
  `d73e203f66a77b1a5f104af270d8acbf196eedae6ebe3bdc41fe6a12efb42a62`; both the artifact test
  and decode-only driver require `malformed_response`, rather than accepting an unknown field.
- Not covered: truncated/oversized/extra response-frame fixtures, attach binary frames, and
  daemon-backed response-loss scenarios.
