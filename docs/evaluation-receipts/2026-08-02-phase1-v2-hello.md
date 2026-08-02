# Receipt: Phase 1 slice 1 — v2 Hello negotiation

- Timestamp (UTC): 2026-08-02T19:15:44Z
- Git commit and dirty-state note: fcb313b61fa1c1344e52469f8a822de13c685d21 with Phase 0
  work, this Phase 1 slice, and the proposed roadmap uncommitted.
- Build artifact digest: sha256:ba801de680c490f7b300d4475c11fdf05f8419986edd8c70a88f6b2722455313
  for target/debug/remudad. The development Hello response correctly labels its compile-time
  build-digest value as development-unverified; a release pipeline must inject
  REMUDA_BUILD_DIGEST before a production receipt can rely on that field.
- Protocol version: v2.0 control frame for Hello only; v0.1 line protocol remains a tested
  compatibility baseline.
- Provider and version: built remudad binary with the built-in mock provider.
- Test layers executed: L0 wire validation plus L1 daemon-subprocess UDS tests. No L2 Tart
  adapter, L3 physical Tart, or L4 consumer claim is made.
- Scenario IDs: G-01 and G-11 from the guarantee ledger.
- Inputs and configured limits: a four-byte big-endian frame length; 64 KiB request,
  256 KiB response, 64 KiB attach-frame, and 1 MiB workspace-read bounds. No image,
  workspace, workload, or bootstrap payload.
- Result: cargo fmt --check, cargo test --workspace (16 tests), and cargo clippy --workspace
  --all-targets -- -D warnings passed.
- Fault injected: an incompatible major version, unknown Hello-body field, unknown envelope
  field, and a 65,537-byte declared frame with no payload.
- Cleanup evidence: every E2E daemon child was terminated and reaped by the shared harness;
  each v2 rejection was followed by a v1 PS request returning an empty session list.
- Secret-marker scan: not applicable—this slice accepts no bootstrap data.
- Controlled-guard-negative result: before implementation, all three public v2 tests failed
  because the v0.1 daemon had no framed-v2 response path. After implementation, the same
  public UDS tests pass and confirm rejection before session creation.
- Follow-up decision: advance to the next Phase 1 test-first slice only after adding red
  daemon-boundary tests for immutable attempt identity, idempotency, and durable persistence.
