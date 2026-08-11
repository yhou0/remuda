# Receipt: GR-05 normal relay cleanup L2 sub-slice

- Date: 2026-08-11
- Scope: the local relay fixture persists `Stopping` through child/private-path work and removes
  its record only after child absence plus relay socket/directory removal succeeds.
- Commands/results: `cargo test -p remudad stop_private_removal_failure --no-fail-fast` (1 focused
  test), `cargo test -p remudad local_relay` (8 tests), and
  `cargo clippy --workspace --all-targets -- -D warnings` passed; `cargo test --workspace
  --no-fail-fast` passed (205 tests across 25 suites).
- Evidence: a running `/bin/sleep` child, `relay.sock`, and owner-private session directory exist
  before stop; after stop all are absent, inspection returns no entry, and a repeated stop succeeds.
- Evidence: a test-only private-directory removal failure occurs after the child is reaped;
  inspection retains `Stopping` and the owner-private directory. A second stop removes it and the
  durable fixture entry.
- Not covered: descriptor-file cleanup, Tart VM delete ordering/retry, or physical cleanup
  evidence.
