# Receipt: DS-03 explicit v5t declared-workload migration L1 slice

- Date: 2026-08-11
- Scope: released `sessions.v5` records with a workload-bearing fingerprint remain fail-closed.
  The separately marked `sessions.v5t` source is the only compatibility record accepted for a
  declared workload: it must carry a closed v6-shaped `declared_v1` launch, and its fingerprint
  must independently declare a workload. No argv is parsed from fingerprint text.
- Commands/results:
  - `cargo test -p remudad frozen_v5t_fixture --no-fail-fast` passed (1 focused test).
  - `cargo test -p remudad v5t_ --no-fail-fast` passed (2 focused tests).
  - `cargo test -p remudad v5_declared_workload --no-fail-fast` passed (1 focused test).
  - `cargo clippy --workspace --all-targets -- -D warnings` passed.
  - `cargo test --workspace --no-fail-fast` passed (192 tests across 21 suites).
- Evidence: the frozen `sessions.v5t` fixture has SHA-256
  `126a866d5930f9476da366598dec4bcf771a5710c252674622f7879c887e0ae3` and migrates exact
  `['/usr/bin/fixture', '--v5t']` argv encoded in its structured durable launch. Missing structured
  facts or a non-workload fingerprint is rejected; the released-v5 declared fingerprint remains
  rejected.
- Not covered: an external v6 fixture publication, non-memory crash recovery, multiple writers,
  provider restart reconciliation, or physical persistence evidence.
