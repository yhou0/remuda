# Receipt: CF-005 response-frame bounds L0 slice

- Date: 2026-08-11
- Scope: two public hex fixtures represent an empty response frame (`00000000`) and one byte above
  the 256 KiB response limit (`00040001`); neither contains a payload or secret.
- Commands/results:
  - `cargo test -p remuda-wire --test conformance_fixtures --no-fail-fast` passed (6 tests).
  - `cargo test -p remuda-conformance --no-fail-fast` passed (10 tests across 3 suites).
  - `cargo run -p remuda-conformance -- decode-only` passed (`23 fixtures passed`).
  - `cargo clippy -p remuda-wire -p remuda-conformance --all-targets -- -D warnings` passed.
  - `cargo test --workspace --no-fail-fast` passed (220 tests across 29 suites).
- Evidence: SHA-256-pinned fixtures decode to exactly four bytes and both produce stable
  `invalid_response_frame_length` before payload allocation. The driver rejects a non-four-byte or
  non-lowercase-hex frame fixture before attempting the parser.
- Not covered: truncated body/extra-frame transport execution and physical attach transport.
