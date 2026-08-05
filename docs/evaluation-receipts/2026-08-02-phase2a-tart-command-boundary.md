# Receipt: Phase 2A local Tart command boundary

- Date (UTC): 2026-08-02T21:56:32Z
- Scope: local L2 evidence for the Tart adapter; no physical VM was created.
- Build state: `feature/phase1-workspace-control-plane` after `b11b6bc`, with this Phase 2A
  slice uncommitted at the time of the receipt.
- Provider identity: a per-test executable that records argv and simulates clone, run, list,
  stop, delete, collision, external loss, and non-zero exit behavior.

## Guaranteed by this receipt

- Finite Tart control commands use a separate process group, observe the configured timeout,
  terminate the group on timeout, and capture no more than the configured output limit.
- A provider list whose stdout reaches the capture limit is rejected rather than parsed as a
  potentially incomplete view of VM reality.
- A malformed `remuda-*` VM name rejects the provider list rather than being silently treated as
  absent provider evidence.
- `tart clone IMAGE remuda-SESSION`, `tart run --no-graphics remuda-SESSION`, `tart stop`, and
  `tart delete` reach the adapter exactly as argv values rather than a shell string.
- An immediate `tart run` failure removes the clone, returns a typed failed StartSession result,
  preserves a durable terminal record, and leaves the daemon usable.
- A clone name collision does not continue to run or delete a potentially foreign VM.
- Stop converges after external VM loss and a repeated stop remains terminal; the background
  wrapper process is reaped on cleanup.
- On daemon restart, external VM loss turns the durable Booting record into Failed without a
  replacement clone.
- Operator CLI settings are constrained to 100–300,000 ms command timeout and 1 KiB–1 MiB
  captured output per stream; direct `TartConfig` construction is rejected outside the same
  policy.
- Startup reconciliation uses the configured timeout; a stalled `tart list` prevents daemon
  startup with bounded, actionable evidence.
- Startup reconciliation also rejects a malformed managed Tart inventory rather than making
  destructive state decisions from it.

## Evidence executed

```text
cargo test -p remudad tart::tests
  8 passed
cargo test -p remudad --test tart_provider_e2e
  7 passed
cargo test -p remudad --bin remudad
  2 passed
cargo clippy -p remudad --all-targets -- -D warnings
  passed
cargo fmt --check
  passed
cargo test --workspace
  86 passed
git diff --check
  passed
```

Build SHA-256:

```text
remudad  4cab66dc7d592c1a8bb7fc046673bcd05fb4faadeb73ad3516d23599d301352a
remuda   b88efb2d38a8d9ce6ffc180f8cdd42ee6c7415364183790755bbf6558d089b0a
```

## Explicitly not claimed

No Tart binary, image, guest readiness, workspace mount, attach transport, bootstrap delivery,
disk admission, daemon-restart reconciliation, or capacity-one lifecycle was physically tested.
Those remain Phase 2A/2B/2C L3 gates and require a dedicated Mac host receipt.
