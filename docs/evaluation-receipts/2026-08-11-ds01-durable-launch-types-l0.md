# Receipt: DS-01 durable launch domain types L0 sub-slice

- Date: 2026-08-11
- Scope: non-secret `DurableLaunch` facts distinguish a legacy record from an exact declared argv
  without parsing fingerprints; relay identity, versions, workspace identity, and status are bounded.
- Commands/results: `cargo test -p remuda-core workload` (4 tests) and
  `cargo clippy -p remuda-core --all-targets -- -D warnings` passed.
- Not covered: v6 file encoding/checksum, migration, `SessionRecord` persistence, provider restart,
  or deletion of the existing provider-local workload map.
