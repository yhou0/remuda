# Receipt: Symphony-compatible Attach transport liveness policy

- Timestamp (UTC): 2026-08-05
- Git commit and dirty-state note: `b11b6bc`; worktree contains the ongoing Phase 1/2A changes and this receipt is uncommitted
- Build artifact digest: not produced; validation used the workspace test build
- Protocol version: v2.0 Hello-first native UDS transport
- Provider and version: Mock provider for executable coverage; no physical Tart claim
- Image reference and digest (if applicable): none
- Host class / physical-host identifier (non-secret): local macOS development host
- Test layers executed (L0–L4): L0/L1 unit, public-daemon integration, and public `remuda` CLI subprocess suites; L4 contract mapping documented, runtime consumer pending
- Scenario IDs from the guarantee ledger: G-06, G-13
- Inputs and configured limits (redacted): Attach transport idle timeout defaults to disabled; CLI accepts `0` or `100..=3,600,000` milliseconds
- Result and typed failures observed: `cargo test --workspace` passed 121 tests in 21 suites; `cargo clippy --workspace --all-targets -- -D warnings` reported no issues; `git diff --check` passed
- Restart/fault injected: short explicit 50 ms bridge timeout remains covered for stalled and early-provider-close negative tests; production default does not apply that test guard
- Cleanup evidence: no provider or VM side effect in the policy tests; existing Mock attach cleanup and reconnect suites remain green
- Secret-marker scan scope and zero-occurrence result: unchanged from the existing Mock bootstrap receipt; this slice introduces no secret-bearing data
- Controlled-guard-negative result: explicit bounded timeout still detects a stalled bridge; the default path no longer turns a healthy silent workload into a transport failure after 30 seconds
- Client surface: `remuda attach SESSION_ID --attempt-id ID --attach-token-file PATH` performs Hello-first authentication and forwards opaque stdin/stdout frames without putting the credential in argv; the subprocess E2E verifies Mock echo and CLI StopSession cleanup
- Follow-up decision: advance the compatibility slice; next owner is the future thin Symphony connector, which must add response-loss/restart reconciliation, capacity wait/no-fallback, terminal cleanup ordering, and post-side-effect new-attempt failover tests before L4 closure
