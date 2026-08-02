# Receipt: Phase 0 public-daemon harness

- Timestamp (UTC): 2026-08-02T18:55:10Z
- Git commit and dirty-state note: `fcb313b61fa1c1344e52469f8a822de13c685d21` with the
  Phase 0 documentation, harness test, and proposed roadmap uncommitted.
- Build artifact digest: `sha256:6946cb862ff8cfe7bd124e34e94b8cf88a9e52e6c2c3701bed0215f47d0dc828`
  (`target/debug/remudad`).
- Toolchain: Cargo `1.85.0`, Rust `1.85.0`.
- Protocol version: current v0.1 line protocol baseline; v2.0 is specified but not
  implemented by this receipt.
- Provider and version: in-process invocation of the built `remudad` binary with the
  built-in `mock` provider.
- Test layers executed: L0 baseline workspace tests and L1 Phase 0 daemon-subprocess
  harness; no L2, L3, or L4 claim.
- Scenario IDs: harness startup failure, incompatible protocol rejection with empty
  session list, forced daemon exit detection, child reaping, and scoped temporary
  directory cleanup.
- Inputs and configured limits: mock daemon, one local UDS below `target/`, no image,
  workspace, workload, or bootstrap payload.
- Result: `cargo fmt --check`, `cargo test --workspace` (13 tests), and
  `cargo clippy --workspace --all-targets -- -D warnings` all passed. The focused
  `phase0_e2e` suite passed 3/3 on a non-sandboxed local run.
- Restart/fault injected: invalid `--provider not-a-provider`; unsupported `HELLO`
  frame against the v0.1 daemon; explicit child termination.
- Cleanup evidence: the harness waits for the terminated child and removes its scoped
  directory (including the stale socket inode). The incompatible frame is followed by
  `PS`, which returns `OK\tEMPTY`; no session record is created.
- Secret-marker scan: not applicable—Phase 0 introduces no bootstrap path or payload.
- Controlled-guard-negative result: the invalid startup input exits non-zero with the
  expected diagnostic; the incompatible protocol request returns a wire error rather
  than being admitted. Both were observed through the binary/UDS boundary.
- Follow-up decision: Phase 0 contract and harness gate is complete. Begin Phase 1
  only with red public-boundary tests for the v2 schema and idempotent session contract;
  do not claim physical Tart behavior from this receipt.
