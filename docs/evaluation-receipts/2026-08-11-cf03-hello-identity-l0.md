# CF-03 L0: typed Hello identity conformance receipt

- Date: 2026-08-11
- Scope: public v2 Hello success response only; no provider allocation, Tart invocation, or
  physical guest claim.
- Evidence:
  - `wire/responses/hello-ok-v2.json` and its exact four-byte frame pin the negotiated v2.0
    version, four configured limits, ordered public operation list, and the non-secret development
    build identity with a SHA-256 manifest entry.
  - `parse_v2_hello_response` rejects an empty success body and requires the exact current version,
    limit inventory, ordered operations, and either `development-unverified` or a lowercase
    `sha256:` artifact digest.
  - The reference Rust CLI validates this typed identity immediately after Hello negotiation; it
    cannot proceed to an operation after a generic-but-incomplete success envelope.
  - `cargo test -p remuda-wire -p remuda-conformance -p remuda --no-fail-fast` passed (56 tests
    across 8 suites), and `cargo run -p remuda-conformance -- decode-only` passed (23 fixtures).
- Not covered: a packaged production artifact digest, physical Tart guest identity, or an
  implementation outside the Rust workspace.
