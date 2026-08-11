# Receipt: DS-03 stale v6 temporary recovery L1 slice

- Date: 2026-08-11
- Scope: opening `sessions.v6` now removes a leftover uncommitted `sessions.v6.tmp` after the
  committed target has been selected. The committed target remains authoritative; an unsafe
  directory at the temporary path fails closed instead of being recursively removed.
- Commands/results:
  - `cargo test -p remudad store::file --no-fail-fast` passes 20 focused tests after the unsafe
    temporary-directory negative is included.
  - `cargo clippy --workspace --all-targets -- -D warnings` passed.
- Evidence: a restart fixture writes one valid committed v6 record and a distinct partial temporary,
  then confirms the record survives unchanged and the temporary is absent after `FileSessionStore::open`.
  A directory in the temporary path is refused and left intact.
- Not covered: injected write/file-sync/directory-sync failures, a versioned v5 declared-workload
  transitional fixture, provider crash recovery, relay inspection, or physical persistence evidence.
