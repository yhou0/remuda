# Receipt: CF-01 Hello conformance fixtures L0 slice

- Date: 2026-08-11
- Scope: public, language-neutral `conformance/` assets freeze one canonical v2 Hello request,
  its exact four-byte length-prefixed frame, and a closed-schema unknown-field negative. The
  manifest pins SHA-256 values and expected typed rejection.
- Commands/results:
  - `cargo test -p remuda-wire --test conformance_fixtures --no-fail-fast` passed (3 tests).
  - `cargo clippy --workspace --all-targets -- -D warnings` passed.
  - `cargo test --workspace --no-fail-fast` passed (200 tests across 22 suites).
- Evidence: `hello-v2.json` has SHA-256
  `b61a24758d81cd4d63217fabe3cd4af1912fc1b47a09a5b48239a014967464af`; its frame begins with
  `000000ad` and parses to the exact Hello request ID/client name. The unknown-field fixture has
  SHA-256 `cbbd0af65923bf8dc8da42c251d6307bb8c6e341fd46e176648ad25144b1e220` and returns the typed
  `malformed_request` error.
- Not covered: additional operations/responses, request-ID mismatch, truncation/oversize cases,
  attach binary data, lifecycle scenarios, a process-level driver, or independent-client evidence.
