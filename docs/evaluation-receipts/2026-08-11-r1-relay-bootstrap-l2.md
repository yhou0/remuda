# Receipt: R1 private launch descriptor — fake relay bootstrap L2 slice

- Date: 2026-08-11
- Git commit and dirty-state note: `a6b74d0` plus this uncommitted relay bootstrap seam, tests,
  and progress documentation.
- Scope: provider-side descriptor delivery over a Unix socket pair. The helper writes one frame,
  half-closes its input direction, and requires exactly
  `REMUDA_RELAY_READY v1 <session_id> <attempt_id>\n` before application bytes are available.
- Test layer: L2 fake relay process boundary. This is not a Tart guest, physical image, or public
  attach protocol claim.
- Commands/results: `cargo fmt --all`; `cargo test -p remudad relay_bootstrap` (2 tests); and
  `cargo clippy -p remudad --all-targets -- -D warnings` passed.
- Happy evidence: the fake relay decodes the descriptor exactly, receives EOF after its prelude,
  returns the exact identity acknowledgement, and then sends a leading NUL application byte that
  remains intact for the provider-side caller.
- Controlled negatives: wrong identity, closed acknowledgement, acknowledgement larger than 512
  bytes, and non-UTF-8 acknowledgement all fail closed before the caller can consume application
  bytes.
- Not covered: `tart exec` composition, VM cleanup, a durable relay endpoint, replay, reconnect,
  or physical guest permissions. The next safe runtime change is the GR state machine; it must
  consume this seam rather than revive the per-attach workload launch.
