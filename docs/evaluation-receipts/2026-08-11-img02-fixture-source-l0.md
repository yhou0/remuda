# Receipt: IMG-02 deterministic fixture source L0 slice

- Date: 2026-08-11
- Scope: `remuda-fixture` is a bounded, framed, network-free workload source for later guest-image
  packaging. It implements PING, binary ECHO, confined workspace WRITE with SHA-256 result,
  IDENTITY, bounded SILENCE, and acknowledged deterministic EXIT.
- Commands/results:
  - `cargo test -p remuda-fixture --no-fail-fast` passed (5 tests across 4 suites).
  - `printf '\000\000\000\004PING' | cargo run -p remuda-fixture -- --session-id ... --attempt-id ...`
    produced a framed `PONG\0<nonce>` response from the real binary.
  - `cargo clippy --workspace --all-targets -- -D warnings` passed.
  - `cargo test --workspace --no-fail-fast` passed (212 tests across 29 suites).
- Evidence: one fixture instance returns the same process nonce for PING, preserves NUL/invalid
  UTF-8 bytes through ECHO, confines WRITE below a non-symlink workspace root and returns the exact
  SHA-256, rejects `../` paths, absent workspace authority, and final/component symlinks, and frames
  EXIT/SILENCE bounds without a network dependency. Its real child-process test proves two PING
  responses preserve one nonce, IDENTITY returns configured facts, and acknowledged EXIT returns 7.
- Not covered: guest relay composition, guest-image install/permissions/manifest, physical Tart
  execution, reconnect across a persistent guest endpoint, or a reproducible image digest.
