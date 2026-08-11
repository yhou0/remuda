# CF-002 L1: incompatible Hello process receipt

- Date: 2026-08-11
- Scope: public v2 Hello version negotiation through a separately spawned `remudad --provider
  mock`; no Tart provider, VM/image, or physical guest claim.
- Evidence:
  - `wire/malformed/hello-unsupported-version.json` is a SHA-256-pinned public fixture carrying
    a v2 envelope whose client supports only v1.0; decode-only validates it as
    `protocol_incompatible`.
  - The process driver sends that fixture as the first control frame and requires a typed Hello
    error with `phase=wire`, `class=author_actionable`, `retryable=false`, and
    `code=protocol_incompatible`.
  - The same running daemon is inspected through its public `PS` command; any `SESSION` record
    fails the scenario, proving negotiation rejection precedes durable session allocation.
  - `cargo test -p remuda-wire -p remuda-conformance --no-fail-fast` passed (36 tests across 6
    suites), and `cargo run -p remuda-conformance -- mock-daemon-process target/debug/remudad`
    passed (8 scenarios).
- Not covered: production build-digest publication, physical Tart capabilities, or an independent
  client implementation.
