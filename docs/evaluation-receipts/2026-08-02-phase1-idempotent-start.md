# Receipt: Phase 1 slice 2 — durable StartSession idempotency

- Timestamp (UTC): 2026-08-02T19:29:41Z
- Git commit and dirty-state note: fcb313b61fa1c1344e52469f8a822de13c685d21 with Phase 0,
  v2 Hello, this slice, and the proposed roadmap uncommitted.
- Build artifact digest: sha256:f6aaef390e3e0c65636456edd0a3e670667c15c29357f04058dbf302e08ba048
  for target/debug/remudad.
- Protocol version: v2.0 framing with Hello and narrow StartSession admission. The
  StartSession body in this slice contains immutable attempt ID, idempotency key, pinned
  image identity, and exact capability facts only.
- Provider and version: built remudad binary with the built-in mock provider.
- Test layers executed: L0 core and store validation plus L1 daemon-subprocess UDS tests.
  No L2 provider fixture, L3 physical Tart, or L4 consumer claim is made.
- Scenario IDs: G-03, G-04, G-10, and G-11 from the guarantee ledger.
- Inputs and configured limits: one digest-pinned mock macOS image, attempt IDs
  att-phase1-a and att-phase1-restart, and independent opaque idempotency keys. No
  workspace, workload, resource, or bootstrap field is accepted in this slice.
- Result: cargo fmt --check, cargo test --workspace (22 tests), and cargo clippy --workspace
  --all-targets -- -D warnings passed.
- Fault injected: replay with the same idempotency key and a distinct immutable attempt;
  daemon termination and restart between the original request and replay; real legacy
  sessions.v1 store fixture at FileSessionStore open.
- Cleanup evidence: every E2E child was reaped. Each temporary UDS directory was removed.
  The file-store migration left sessions.v1 in place and created sessions.v2 atomically.
- Secret-marker scan: not applicable—this admission slice accepts no bootstrap payload.
- Controlled-guard-negative result: before implementation, the public StartSession E2E tests
  failed because v2 rejected the operation. After implementation, same-key replay returns
  the same session ID, conflicting reuse returns author_actionable with
  idempotency_conflict, and restart replay returns the original durable session record.
- Follow-up decision: proceed to red tests for expanded lifecycle states and crash-point
  reconciliation. Do not treat the current running phase as attach-ready workload evidence.
