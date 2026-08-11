# Receipt: CF-01 Hello conformance fixtures L0 slice

- Date: 2026-08-11
- Scope: public, language-neutral `conformance/` assets freeze one canonical v2 Hello request,
  its exact four-byte length-prefixed frame, a successful Hello response, and closed-schema/
  response-correlation negatives. The manifest pins SHA-256 values and expected typed outcomes.
- Commands/results:
  - `cargo test -p remuda-wire --test conformance_fixtures --no-fail-fast` passed (5 tests).
  - `cargo test -p remuda client --no-fail-fast` passed (7 focused client tests).
  - `cargo clippy --workspace --all-targets -- -D warnings` passed.
  - `cargo test --workspace --no-fail-fast` passed (202 tests across 22 suites).
- Evidence: `hello-v2.json` has SHA-256
  `b61a24758d81cd4d63217fabe3cd4af1912fc1b47a09a5b48239a014967464af`; its frame begins with
  `000000ad` and parses to the exact Hello request ID/client name. The unknown-field fixture has
  SHA-256 `cbbd0af65923bf8dc8da42c251d6307bb8c6e341fd46e176648ad25144b1e220` and returns the typed
  `malformed_request` error. The response mismatch fixture has SHA-256
  `d5028227ba363c38aeb25f5a8816bf069ba13b1c4d68b4e004dcf09d448d2bd4` and produces the structural
  `request_id_mismatch` error without relying on evidence prose.
- Evidence: the reference Rust client validates Hello, ordinary operation, and AttachSession
  response envelopes through the same public parser; its typed-error fixture carries every
  required closed-schema field.
- Evidence: the declared-workload StartSession fixture has SHA-256
  `4539c3ae399a653f5c847cc588e101fbce23e4ecc769d605ace94fb98b04d463` and preserves its exact
  two-element argv; the workload unknown-field fixture has SHA-256
  `e297da980f9730d27da01cdb71f865fea2443f0f5167bfbca54a9298c1b54efa` and is rejected as
  `malformed_request`.
- Not covered: additional operations/responses, truncation/oversize cases,
  attach binary data, lifecycle scenarios, a process-level driver, or independent-client evidence.
