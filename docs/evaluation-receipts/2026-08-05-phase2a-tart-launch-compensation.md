# Receipt: Phase 2A Tart short-lived launch compensation

- Timestamp (UTC): 2026-08-05
- Git commit and dirty-state note: `a5853f2` (`fix(tart): widen bounded launch failure observation`); worktree was clean after the code commit
- Build artifact digest: not produced; validation used the workspace test build
- Protocol version: v2.0 Hello-first native UDS transport
- Provider and version: fake Tart executable through the production `TartProvider`; no physical VM claim
- Image reference and digest (if applicable): fake request uses the fixed test digest `sha256:aaaaaaaa…`
- Host class / physical-host identifier (non-secret): local macOS development host
- Test layers executed (L0–L4): L0 Tart provider unit tests and L2 fake-executable public daemon E2E; no L3/L4 claim
- Scenario IDs from the guarantee ledger: G-09, G-10, G-12
- Inputs and configured limits (redacted): bounded launch observation window `250 ms`; finite Tart command timeout remains `100..=300000 ms`; fake `run` exits with failure after a short delay
- Result and typed failures observed: `cargo test --workspace -- --test-threads=1` passed 123 tests in 21 suites; `cargo clippy --workspace --all-targets -- -D warnings` reported no issues; `cargo fmt --all -- --check` and `git diff --check` passed. Parallel fake-Tart runs on this host showed scheduler-induced wall-clock flakes, so the receipt uses the deterministic serial gate.
- Restart/fault injected: the fake Tart `run` process fails after a short delay; the pre-fix 25 ms observation window returned an incorrect `ok:true` Booting response, while the 250 ms bounded window returns typed StartSession failure and compensates the clone
- Cleanup evidence: the fake VM marker is removed, the durable session converges to `destroyed`, the daemon remains usable, and startup-timeout paths now kill and reap the child process
- Secret-marker scan scope and zero-occurrence result: fake provider argv/call logs and durable session output contain no bearer or bootstrap secret
- Controlled-guard-negative result: the short-lived failure E2E is red with the old 25 ms policy and green with the 250 ms policy
- Follow-up decision: advance local L2 coverage; physical Tart readiness, attach, workspace, bootstrap, capacity-one reuse, and Symphony L4 remain blocked on their dedicated environments and consumer adapter
