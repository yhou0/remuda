# Receipt: Phase 1 lifecycle, Hello-first boundary, and v2 CLI slice

- Timestamp (UTC): 2026-08-02T20:03:43Z
- Git commit and dirty-state note: fcb313b61fa1c1344e52469f8a822de13c685d21 with the
  Phase 0 artifacts, all Phase 1 slices, CLI changes, and the proposed roadmap uncommitted.
- Build artifact digest: sha256:aa46c24ff2930bd37c3fce2482bb04c44a205a210a3f66d1923601ba06b1a7d8
  for target/debug/remudad and
  sha256:7eca00e671f4484acc85109ac5bde1e37f7feb94da14720d6eee7fc1754cd776
  for target/debug/remuda.
- Protocol version: v2.0 framed JSON. Every v2 connection must first negotiate Hello,
  then carries one Doctor, StartSession, InspectSessions, or StopSession request.
- Provider and version: built-in mock provider from the same workspace build.
- Image reference and digest: ghcr.io/example/macos with the test-only all-a SHA-256
  digest. No physical image was fetched or launched.
- Host class / physical-host identifier: local development host; no Tart or other
  physical VM provider was exercised.
- Test layers executed: L0 core/wire/store tests; L1 real daemon-subprocess UDS tests;
  client-to-real-daemon-handler UDS test. No L2 fake-Tart, L3 physical, or L4 consumer
  claim is made.
- Scenario IDs from the guarantee ledger: G-01, G-02, G-03, G-09, G-10, and G-11.
- Inputs and configured limits (redacted): v2 control requests are limited to 64 KiB and
  responses to 256 KiB; the mock daemon capacity is one or two sessions depending on
  the test; start requests contain only attempt ID, opaque idempotency key, pinned
  image identity, and exact capability facts.
- Result and typed failures observed: cargo test --workspace passed 34 tests; cargo
  clippy --workspace --all-targets -- -D warnings, cargo fmt --check, and git diff
  --check passed. Tests observe protocol_incompatible, malformed_request,
  frame_too_large, hello_required, idempotency_conflict, capacity_busy, a malformed
  operation attributed to its actual operation name, and injected transient store
  failures where relevant.
- Restart/fault injected: v2 operation before Hello; malformed v2 StartSession after
  Hello; changed idempotency-key replay;
  daemon restart between initial start and replay; failure when persisting Booting after
  provider creation; one failure when persisting Destroyed; an interrupted Provisioning
  record with an extant mock resource; and provider-side external loss.
- Cleanup evidence: the Booting-save failure test proves the created mock resource is
  absent and the durable record reaches Destroyed. The Destroyed-save failure test
  leaves Stopping durable and a repeated Stop completes cleanup. Provisioning
  reconciliation destroys the seeded provider resource. Subprocess UDS harnesses reap
  every child and remove their temporary directories.
- Secret-marker scan scope and zero-occurrence result: not applicable. This slice
  accepts no bootstrap payload and has no workspace or attach byte stream.
- Controlled-guard-negative result: the direct StartSession-without-Hello E2E was red
  before the handshake guard and now receives hello_required without a durable session.
  The injected Booting-save test was red before compensation and now proves provider
  absence after failure.
- Follow-up decision: advance to the next Phase 1 slice only with explicit partial
  status. Attach identity, reconnect semantics, safe workspace operations, bootstrap
  delivery, full crash matrix, and physical Tart evidence remain open.
