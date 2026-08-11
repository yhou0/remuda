# Receipt: GR-01 guest relay state model L0 slice

- Date: 2026-08-11
- Git commit and dirty-state note: `053af12` plus this uncommitted state model, ADR, tests, and
  progress documentation.
- Decision: `StartingChild` is the only guest relay state permitted to create a workload process;
  `Attached -> Ready` is detach, not restart; `Stopped` and `Failed` are terminal.
- Test layer: L0 pure domain state transition tests. No child, socket, provider, VM, or physical
  guest claim is made.
- Commands/results: `cargo fmt --all`; `cargo test -p remuda-core relay` (3 tests, including the
  existing core test); and `cargo clippy -p remuda-core --all-targets -- -D warnings` passed.
- Controlled negative: every undeclared source/target pair among all eight stable relay states is
  rejected; no terminal state has an outgoing edge.
- Next action: GR-02 must bind this model to a confined local Unix-socket fixture and prove that
  identical bootstrap races start one deterministic child while conflicts expose no bytes.
