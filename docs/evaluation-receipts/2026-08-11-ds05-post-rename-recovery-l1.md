# Receipt: DS-05 post-rename recovery L1 slice

- Date: 2026-08-11
- Scope: a test-only `FileSessionStore` fault hook fails immediately after a successful atomic
  rename and before parent-directory sync. The failed caller cannot be treated as proof that the
  old state remains authoritative: reopening reads the newly committed v6 record.
- Commands/results:
  - `cargo test -p remudad pre_write_failure_retains --no-fail-fast` passed (1 focused test).
  - `cargo test -p remudad reopen_reconciles_a_post_commit_file_provisioning --no-fail-fast`
    passed (1 focused test).
  - `cargo test -p remudad reopened_file_ --no-fail-fast` passed (2 focused tests).
  - `cargo test -p remudad reopened_file_stopping_record_after_provider_deletion --no-fail-fast`
    passed (1 focused test).
  - `cargo test -p remudad reopened_file_committed_destroyed --no-fail-fast` passed (1 focused
    test).
  - `cargo test -p remudad store::file --no-fail-fast` passed (23 focused tests).
  - `cargo clippy --workspace --all-targets -- -D warnings` passed.
  - `cargo test --workspace --no-fail-fast` passed (197 tests across 21 suites).
- Evidence: a failure before temporary-file creation leaves the Accepted record authoritative and
  leaves no `sessions.v6.tmp`; reopening reads that exact Accepted record.
- Evidence: an Accepted record is written, its Provisioning replacement hits the injected
  post-rename error, and a fresh `FileSessionStore::open` reads the exact Provisioning record.
- Evidence: a separate pre-rename fault leaves the Accepted record authoritative, and reopening
  removes the incomplete temporary rather than accepting the Provisioning replacement.
- Evidence: a daemon/store double commits `Provisioning` then returns an error; no provider create
  occurs, and a fresh daemon reconciles the resource-absent record to `Failed`.
- Evidence: the same Provisioning double-commit/restart path uses an actual on-disk
  `FileSessionStore`; after reopening, reconciliation still produces `Failed` with zero provider
  create calls.
- Evidence: actual reopened file stores also cover a declared `Booting` record, which compensates
  its existing resource when exact relay inspection is unavailable, and a `Stopping` record, which
  resumes cleanup; both finish `Destroyed`.
- Evidence: an actual file-backed `Stopping` record whose provider resource was deleted before the
  terminal save uses provider absence as cleanup proof on reopen and writes `Destroyed`.
- Evidence: an actual `FileSessionStore` commits `Destroyed` after provider deletion and then
  reports an injected error; reopening retains that terminal record and does not repeat cleanup.
- Evidence: a separate daemon/store double commits `Booting` then returns an error; the daemon
  destroys its created provider resource and durably records `Destroyed`.
- Evidence: a committed `Stopping` error leaves the resource intact for the failing caller, and a
  fresh daemon observes that durable cleanup intent plus provider presence, then destroys it.
- Evidence: a committed `Destroyed` error occurs after provider deletion; a fresh daemon retains
  the terminal record and does not repeat cleanup.
- Not covered: operating-system file/directory-sync fault injection, multiple writers, relay
  restart reconciliation, or
  physical host crash evidence.
