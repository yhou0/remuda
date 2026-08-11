# Receipt: CF-007 typed operation-error fixture L0 slice

- Date: 2026-08-11
- Scope: the public conformance corpus fixes one Doctor `capacity_busy` failure as a closed v2
  envelope. Consumers must validate operation, phase, class, retryability, and code structurally;
  evidence prose is intentionally not an assertion target.
- Commands/results:
  - `cargo test -p remuda-wire --test conformance_fixtures --no-fail-fast` passed (6 tests).
  - `cargo test -p remuda-conformance --no-fail-fast` passed (2 tests across 3 suites).
  - `cargo run -p remuda-conformance -- decode-only` passed (`8 fixtures passed`).
  - `cargo clippy -p remuda-wire -p remuda-conformance --all-targets -- -D warnings` passed.
  - `cargo test --workspace --no-fail-fast` passed (210 tests across 28 suites).
- Evidence: `doctor-capacity-busy-v2.json` SHA-256 is
  `c41acc9483361f869292d39e903aa953a86301bcf02abfba67b5125c2d691dbb` and decodes only as
  `ok:false` with no body and an error whose fields are `Doctor`, `admission`, `capacity_busy`,
  `false`, and `capacity_busy`. The public decode-only driver rejects drift in any of those fields.
- Not covered: a daemon-backed capacity scenario, response framing/truncation boundaries, attach
  binary fixtures, lifecycle scenarios, and independent-client evidence.
