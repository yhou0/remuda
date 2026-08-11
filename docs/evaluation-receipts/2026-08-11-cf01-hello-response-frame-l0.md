# Receipt: CF-01 successful Hello response frame L0 slice

- Date: 2026-08-11
- Scope: the public corpus now pins the exact four-byte big-endian frame for its successful Hello
  response, alongside the existing request frame and JSON SHA-256.
- Commands/results:
  - `cargo test -p remuda-wire --test conformance_fixtures --no-fail-fast` passed (6 tests).
  - `cargo test -p remuda-conformance --no-fail-fast` passed (5 tests across 3 suites).
  - `cargo run -p remuda-conformance -- decode-only` passed (`15 fixtures passed`).
  - `cargo clippy -p remuda-wire -p remuda-conformance --all-targets -- -D warnings` passed.
  - `cargo test --workspace --no-fail-fast` passed (215 tests across 29 suites).
- Evidence: `wire/frames/hello-ok-v2.hex` begins `00000053`, exactly matches the 83-byte public
  JSON response, and is checked with response (not request) frame bounds before typed decoding.
- Not covered: malformed/truncated/extra response frames, attach binary frames, and lifecycle
  scenarios beyond the currently published corpus.
