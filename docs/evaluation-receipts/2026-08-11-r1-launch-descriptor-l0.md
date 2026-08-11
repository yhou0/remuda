# Receipt: R1 private launch descriptor — LD-01/LD-02 L0 slice

- Date: 2026-08-11
- Git commit and dirty-state note: `9fa62a3` with ADR 0003, the private descriptor domain model,
  tests, and progress documentation uncommitted.
- Decision: fixed `remuda-relay bootstrap`; one private 4-byte big-endian length prefix followed
  by a closed descriptor-v1 JSON payload limited to 65,536 bytes.
- Test layers executed: L0 core validation/redaction and full workspace regression. No L2 fake
  relay delivery, L3 Tart canary, or L4 consumer claim is made.
- Commands/results: `cargo fmt --all -- --check`; `cargo test -p remuda-core` (15 tests);
  `cargo clippy -p remuda-core --all-targets -- -D warnings`; and `cargo test --workspace`
  (141 tests) all passed. The workspace suite was run with the host permission required to bind
  its temporary Unix-domain sockets.
- Covered behavior: descriptor version, pinned image identity, monotonic non-zero expiry window,
  exact relay protocol/frame cap, preserved session/attempt/workload facts, and diagnostic
  redaction of a seeded bootstrap marker and workload name.
- Controlled negative: unsupported descriptor/relay versions, an invalid relay size, zero/equal
  timestamps, and a mutable image reference are rejected before any provider work.
- Not covered: JSON serialization/deserialization, unknown-field or nesting rejection, partial
  frame handling, descriptor/application byte separation, guest replay, permissions, cleanup, or
  physical delivery. Those are LD-03 through LD-05 obligations.
- Next action: implement the provider-private closed canonical codec and frame reader for LD-03;
  do not wire the descriptor into Tart until its L2 tests exist.
