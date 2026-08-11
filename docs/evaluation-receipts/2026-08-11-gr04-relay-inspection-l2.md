# Receipt: GR-04 relay inspection and restart gate L1/L2 slice

- Date: 2026-08-11
- Scope: providers can return non-secret relay inspection evidence containing session ID, attempt
  ID, relay identity, and guest relay phase. During restart, a declared `Booting` or `Running`
  record remains only when every immutable fact matches and the relay is `Ready` or `Attached`.
  Matching evidence promotes durable `starting` to `ready`; unavailable, terminal, or mismatched
  evidence converges through VM cleanup instead of launching a replacement.
- Commands/results:
  - `cargo test -p remudad relay_inspection --no-fail-fast` passed (2 focused Tart/parser tests).
  - `cargo test -p remudad restart_promotes_a_matching_declared_relay --no-fail-fast` passed.
  - `cargo test -p remudad restart_compensates_a_declared_workload --no-fail-fast` passed.
  - `cargo test -p remudad local_relay --no-fail-fast` passed (6 focused fixture tests).
  - `cargo clippy --workspace --all-targets -- -D warnings` passed.
  - `cargo test --workspace --no-fail-fast` passed (188 tests across 21 suites) in the controlled
    environment because the sandbox blocks Unix-socket binding.
- Evidence: the local fixture returns exact, descriptor-derived inspection evidence without a
  second child. Fake-Tart executes only `/usr/local/libexec/remuda-relay inspect`; the parser rejects
  malformed or unknown phases. Daemon tests prove exact inspection promotion without a second create
  and cleanup when the reported attempt conflicts. The closed private launch descriptor now delivers
  its immutable relay identity to the guest, allowing a real relay to echo the fact being compared.
- Not covered: guest-image inspect implementation, persistent endpoint reattachment, physical Tart
  VM proof, concurrent inspect/stop races, or provider inspection timeouts beyond Tart command bounds.
