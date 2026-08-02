# Receipt: Phase 1 protocol, lifecycle, workspace, and local-boundary hardening

- Timestamp (UTC): 2026-08-02T21:09:14Z
- Git commit and dirty-state note: fcb313b61fa1c1344e52469f8a822de13c685d21 with all
  Phase 0 and Phase 1 changes uncommitted.
- Build artifact digest: sha256:4c6338eb06b3a91958b7cd56e2f9cb813c16a006ae24338c85a3c8f612a61292
  for target/debug/remudad and
  sha256:b88efb2d38a8d9ce6ffc180f8cdd42ee6c7415364183790755bbf6558d089b0a
  for target/debug/remuda.
- Protocol version: v2.0 framed JSON with Hello-first negotiation, one post-Hello control
  operation, 64 KiB request, 256 KiB response, 8 KiB evidence, 32 JSON nesting levels,
  500 workspace-list entries, and 128 KiB raw workspace reads encoded as base64.
- Provider and version: built-in mock provider from this workspace build.
- Host class / physical-host identifier: local development host. No Tart image, VM, or
  physical provider was exercised.
- Test layers executed: L0 core/wire/store tests, L1 real UDS daemon subprocess tests,
  and a public remuda CLI process connected to a real daemon handler. No L2 fake-Tart,
  L3 physical, or L4 consumer claim is made.
- Scenario IDs from the guarantee ledger: G-01, G-02, G-03, G-07, G-09, G-10, and G-11.
- Inputs and configured limits (redacted): 70 workspace tests used the mock provider;
  concurrent admission used capacity one; oversized inspection seeded 512 durable records
  with bounded test metadata; host-workspace roots were temporary test directories only;
  no bootstrap bytes or workload bytes were accepted. Boundary tests encoded the maximum
  128 KiB raw read and 500 entries with 255-byte names inside the control-frame limit.
- Result and typed failures observed: cargo test --workspace passed 70 tests. Cargo fmt
  --check, cargo clippy --workspace --all-targets -- -D warnings, and git diff --check
  passed. Public-path tests observed hello_required, malformed_request,
  json_nesting_too_deep, response_too_large, protocol_incompatible, and capacity_busy
  where relevant, plus workspace_access_rejected for a symlink escape. The v2 client
  now returns a non-zero command result after printing a typed `ok:false` response.
- Restart/fault injected: concurrent distinct start requests, provider create that
  creates then returns an error, failure saving Booting after create, failure saving
  Destroyed once, interrupted Provisioning with an extant resource, a mismatched Hello
  response request ID, malformed post-Hello operation, oversized inspection response, and
  over-nested JSON, inaccessible workspace admission, root disappearance after an
  idempotent replay, different-root idempotency conflict, descriptor symlink escape, and
  stop with workspace preservation. A real daemon also migrated a v1 store fixture,
  reconciled its absent mock resource to Failed, exposed it for inspection, and returned
  the resource-absent terminal StopSession result.
- Cleanup evidence: all create-after-error and Booting-save failure tests prove mock
  resource absence and a durable Destroyed record. A repeated stop resumes a durable
  Stopping plan. Reconciliation removes an interrupted Provisioning resource. Socket
  parents and durable state directories are mode 0700; socket and session files are mode
  0600 in regression tests. The public workspace L1 test preserves its fixture bytes after
  StopSession; cleanup never targets the durable host root. Existing state directories and
  socket parents are rejected before mutation when they are symlinks or have another UID.
- Secret-marker scan scope and zero-occurrence result: no bootstrap delivery exists in this
  slice. Public workspace responses return only base64 fixture bytes and a mode label; they
  do not return the absolute host root or the symlink target's secret fixture.
- Controlled-guard-negative result: the post-create provider fault and Booting-save
  fault were red before daemon compensation; mismatched Hello correlation, over-nested
  input, workspace traversal, and oversized workspace read were red before their
  corresponding client/wire guards.
- Follow-up decision: advance only through independent test-first slices for attach identity
  and reconnect, bootstrap delivery/redaction, remaining crash points, and a fake/physical
  Tart provider path. This mock receipt does not close physical mount or workload guarantees.
