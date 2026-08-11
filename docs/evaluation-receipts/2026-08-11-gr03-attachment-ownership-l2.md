# Receipt: GR-03 sequential attachment ownership L2 sub-slice

- Date: 2026-08-11
- Git commit and dirty-state note: `285bc7b` (local relay fixture commit) plus this uncommitted
  attachment-ownership behavior, tests, and progress documentation.
- Scope: the local relay fixture accepts only the immutable session/attempt pair, allows one
  sequential caller, records detach as `Attached -> Ready`, and reconnects to the same child PID.
  The relay retains child stdin and its stdout worker targets only the current attachment.
- Test layer: L2 fixture state/process/byte boundary. No public AttachSession transport claim is made.
- Commands/results: `cargo fmt --all`; `cargo test -p remudad local_relay` (4 tests); and
  `cargo clippy -p remudad --all-targets -- -D warnings` passed with the host permission required
  for its temporary Unix-domain socket/process fixture.
- Controlled negatives: a wrong attempt is rejected before attachment and a concurrent second
  attachment returns busy while the original child remains owned by the first caller.
- Byte evidence: `/bin/cat` echoes binary NUL and `0xff` payloads before and after detach using
  the original PID; caller disconnect does not EOF the relay-held child stdin.
- Not covered: public-frame half-close, output retention during a detach gap, relay acknowledgement
  on this endpoint, daemon restart inspection, Tart composition, or physical reconnect. Those remain
  required before GR-03 is complete.
