# Receipt: Phase 1 Milestone A public-boundary quickstart

- Timestamp (UTC): 2026-08-05T19:03:15Z
- Git commit and dirty-state note: `b977e0e`; worktree contains the documented usability and quickstart changes under evaluation
- Build artifact digest: not produced; validation used the workspace test and example builds
- Protocol version: v2.0 Hello-first native UDS transport
- Provider and version: `MockProvider` through the production `remudad` UDS handler
- Image reference and digest (if applicable): fixed mock reference `ghcr.io/example/remuda-macos@sha256:aaaaaaaa…`
- Host class / physical-host identifier (non-secret): local development host; no physical Tart claim
- Test layers executed (L0–L4): L0 wire/domain behavior through the example's public request shapes; L1 public UDS quickstart; L1 CLI subprocess E2E
- Scenario IDs from the guarantee ledger: G-03, G-05, G-06, G-07, G-09, G-11
- Inputs and configured limits (redacted): one Mock capacity slot; generated attempt/idempotency identity; bounded attach and workspace frames
- Result and typed failures observed: the quickstart admitted one session, attached and reattached the same attempt, listed/read the declared workspace, and stopped to `destroyed`; six CLI subprocess E2E cases passed, including help discovery, invalid-start diagnostics, and capability mismatch
- Restart/fault injected: no restart claim; this receipt covers the happy public onboarding path and local CLI validation only
- Cleanup evidence: the quickstart server joined, the session reached `destroyed`, and its temporary UDS/workspace directory was removed by the example guard
- Secret-marker scan scope and zero-occurrence result: attach credential was held in memory only by the example and was not printed; no secret marker was emitted
- Controlled-guard-negative result: invalid CLI start without `--idempotency-key` exits non-zero with an actionable help hint; no daemon connection is required
- Follow-up decision: advance Milestone A locally; next gates are clean-checkout onboarding evidence, a minimal guest-image contract, and physical Tart workload/attach/workspace proof
