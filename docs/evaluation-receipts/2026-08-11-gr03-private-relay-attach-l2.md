# Receipt: GR-03 private relay attach L2 slice

- Date: 2026-08-11
- Scope: declared Tart attachment now invokes only the fixed private guest command
  `/usr/local/libexec/remuda-relay attach`. Before the host bridges any application bytes, it writes
  one canonical JSON attach frame behind a 4-byte big-endian length prefix (maximum 4,096 bytes)
  and requires the exact session/attempt acknowledgement. The raw session-scoped attach bearer
  travels only on that private stdio stream; it is not added to durable records, public frames,
  argv, environment, or diagnostics.
- Commands/results:
  - `cargo test -p remudad relay_attach --no-fail-fast` passed (3 focused tests).
  - `cargo test -p remudad tart::tests --no-fail-fast` passed (13 focused tests).
  - `cargo test -p remudad --no-fail-fast` passed (120 tests across 15 suites). It was run in the
    controlled environment because the sandbox prohibits Unix-socket binding.
  - `cargo clippy --workspace --all-targets -- -D warnings` passed.
- Evidence: private-frame tests cover canonical parsing, 4,096-byte rejection, exact
  session/attempt verifier checks, bearer redaction, application-byte boundary preservation, and
  acknowledgement mismatch refusal. Fake-Tart tests prove fixed-entrypoint argv, exact attach
  acknowledgement gating, bridge echo without re-executing workload argv, and absence of a seeded
  raw bearer from the recorded Tart argv.
- Not covered: production guest relay parsing or SHA-256 bearer verification, a persistent guest
  relay endpoint, concurrent-attach refusal in Tart, daemon-restart reattachment, failure-retry
  cleanup, or physical-image evidence.
