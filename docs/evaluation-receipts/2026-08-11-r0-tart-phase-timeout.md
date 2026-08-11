# Receipt: R0 fake-Tart phase-specific timeout stabilization

- Date: 2026-08-11
- Git commit and dirty-state note: `ae9fa35` (GR-03 ownership commit) plus this uncommitted test-bound
  change and documentation.
- Change: the guest-agent-unavailable compensation scenario uses a 2,000ms Tart command bound.
  It prevents startup Doctor's bounded `list` probe from being mistaken for the scenario's guest
  relay/agent failure. The dedicated 100ms slow-`list` test remains unchanged.
- Focused result: `public_daemon_compensates_when_tart_guest_agent_never_becomes_ready` passed.
- Regression result: `cargo test --workspace` passed three consecutive times, each with 153 tests
  across 21 suites (5.50s, 5.47s, and 5.54s). The suite used the host permission needed for
  temporary Unix-domain sockets.
- Remaining R0 work: freeze legacy store and v2 wire fixtures, obtain clean CI evidence, and keep
  generated/secret-fixture checks current. This receipt does not close R1 or physical Tart proof.
