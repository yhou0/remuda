# CF-006 L1: wrong attach attempt identity process receipt

- Date: 2026-08-11
- Scope: public `AttachSession` identity rejection through a separately spawned Mock daemon; no
  Tart, image, VM, or physical guest claim.
- Evidence:
  - The public `attach-wrong-attempt` fixture pins a correct-credential, wrong-attempt
    `AttachSession` contract with typed `attach_rejected` and zero workload bytes.
  - The process driver obtains a runtime token but sends a different valid attempt identifier.
    It requires a non-retryable `author_actionable` AttachSession error, EOF after its control
    frame, and exactly one unchanged durable session through public `PS` readback.
  - `cargo test -p remuda-conformance --no-fail-fast` passed (12 tests across 3 suites), Clippy
    passed, and the process runner passed all 10 scenarios.
- Not covered: physical relay identity enforcement or an external client implementation.
