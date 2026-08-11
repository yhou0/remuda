# CF-015 L1: wrong attach credential process receipt

- Date: 2026-08-11
- Scope: public `AttachSession` rejection through a separately spawned Mock daemon; no Tart,
  image, VM, or physical guest claim.
- Evidence:
  - The public `attach-wrong-token` fixture pins an `AttachSession` wrong-credential contract:
    typed `attach_rejected` and zero workload bytes.
  - The process driver obtains an ephemeral Start response token, changes one hexadecimal byte only
    in memory, and sends it after a fresh Hello. No credential value is checked into the corpus or
    emitted in errors.
  - It requires a non-retryable `author_actionable` AttachSession error, EOF immediately after the
    control response, and exactly one unchanged durable session from public `PS` readback.
  - `cargo test -p remuda-conformance -p remuda-wire --no-fail-fast` passed (36 tests across 6
    suites); the process runner passed all 9 scenarios.
- Not covered: wrong attempt identity, physical relay byte isolation, or an external client.
