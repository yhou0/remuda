# BASE-01 L1: finite Tart command timing margin receipt

- Date: 2026-08-11
- Scope: fake Tart control-command timeout only; no Tart VM, clone, image, or physical-provider
  claim.
- Evidence:
  - The slow-`list` negative configures a 300 ms finite-command timeout while its fake command
    sleeps for 2 seconds. It still requires `ProviderError::Unavailable` evidence containing
    `timed out`.
  - The wall-clock assertion is `< 1500 ms`, leaving host scheduling and process-group reaping
    margin while remaining below the fake command's 2-second sleep; it therefore fails if the
    provider waits for the finite command to finish.
  - The focused test passed in three consecutive direct runs (about 300 ms each).
  - Three consecutive `cargo test --workspace --no-fail-fast` runs passed (224 tests across 29
    suites: 7.15 s, 6.59 s, and 6.88 s). `cargo clippy --workspace --all-targets -- -D warnings`
    also passed.
- Not covered: timing under CI contention, a physical Tart command, or guest relay behavior.
