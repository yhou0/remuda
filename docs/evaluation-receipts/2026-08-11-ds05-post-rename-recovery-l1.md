# Receipt: DS-05 post-rename recovery L1 slice

- Date: 2026-08-11
- Scope: a test-only `FileSessionStore` fault hook fails immediately after a successful atomic
  rename and before parent-directory sync. The failed caller cannot be treated as proof that the
  old state remains authoritative: reopening reads the newly committed v6 record.
- Commands/results:
  - `cargo test -p remudad store::file --no-fail-fast` passed (21 focused tests).
  - `cargo clippy --workspace --all-targets -- -D warnings` passed.
- Evidence: an Accepted record is written, its Provisioning replacement hits the injected
  post-rename error, and a fresh `FileSessionStore::open` reads the exact Provisioning record.
- Not covered: pre-write/file-sync/parent-sync operating-system fault injection, daemon
  compensation after uncertain persistence, multiple writers, relay restart reconciliation, or
  physical host crash evidence.
