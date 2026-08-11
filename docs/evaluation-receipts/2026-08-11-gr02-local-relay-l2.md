# Receipt: GR-02 local Unix-socket relay fixture L2 slice

- Date: 2026-08-11
- Git commit and dirty-state note: `fb2b0a0` (state-model commit) plus this uncommitted local relay
  fixture, tests, and progress documentation.
- Scope: deterministic host-local fixture that represents the future guest relay ownership seam;
  it is not a production host fallback or a Tart image claim.
- Test layer: L2 process/socket boundary. The fixture creates a new mode-0700 root and session
  directory, binds a mode-0600 Unix socket, and launches the declared argv directly without a
  shell.
- Commands/results: `cargo fmt --all`; `cargo test -p remudad local_relay` (7 tests);
  `cargo test -p remudad exited_child_becomes_terminal --no-fail-fast` (1 focused test); and
  `cargo clippy --workspace --all-targets -- -D warnings` passed. The socket/process test ran
  with host permission because the sandbox forbids its temporary Unix-domain socket operation.
- Happy evidence: `/bin/sleep 60` starts once; inspect reports `Ready` without side effect; an
  identical descriptor returns the original PID rather than spawning another child.
- Controlled negatives: a conflicting immutable attempt for the same session returns conflict;
  a pre-existing private root is refused before socket/child work; and an observed child exit is
  terminal, so neither attach nor an identical immutable bootstrap can launch a replacement.
- Not covered: runtime owner checks after a malicious mode/symlink mutation, an attach bridge,
  output semantics, graceful-stop retry, daemon restart, Tart composition, or physical guest
  evidence.
