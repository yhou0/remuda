# Contributing to Remuda

Thank you for helping build a dependable worker fleet for agents.

## Before changing code

Open an issue or discussion for changes that affect the provider contract, wire
protocol, lifecycle states, or security boundary. These changes are cheap to discuss
before they become compatibility commitments.

Keep pull requests narrow. Do not mix refactors with behavioral changes, and do not add
a provider-specific shortcut that bypasses the daemon's admission owner.

## Local checks

Run these commands before submitting a pull request:

```sh
cargo fmt --check
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
```

Tests should show the relevant invariant, not merely improve coverage. For example,
admission tests must demonstrate that a rejected request makes no provider side effect.

## Commit and pull request guidance

Use imperative commit subjects, explain the user-visible behavior in the pull request,
and include tests for changed state-machine edges. Never include credentials, private
hostnames, production artifacts, or material copied from a private system.

## Contributor license

By contributing, you agree that your contributions may be licensed under the Apache
License 2.0, as described in [LICENSE](LICENSE).
