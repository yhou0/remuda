# Receipt: GR-05 normal relay cleanup L2 sub-slice

- Date: 2026-08-11
- Scope: the local relay fixture persists `Stopping` through child/private-path work and removes
  its record only after child absence plus relay socket/directory removal succeeds.
- Commands/results: `cargo test -p remudad local_relay` (6 tests) and
  `cargo clippy -p remudad --all-targets -- -D warnings` passed.
- Evidence: a running `/bin/sleep` child, `relay.sock`, and owner-private session directory exist
  before stop; after stop all are absent, inspection returns no entry, and a repeated stop succeeds.
- Not covered: permission/delete failure injection, retry after an incomplete stop, descriptor-file
  cleanup, Tart VM delete ordering, or physical cleanup evidence.
