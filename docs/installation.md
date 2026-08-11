# Installing Remuda

Remuda is a host-local runtime toolkit, not a hosted web service. `remuda` is the thin client and
`remudad` is the daemon that must run on the Mac which owns the Tart installation, approved VM
image, local capacity, and Unix socket. Each user or CI host therefore installs its own copy; the
current project does not expose a public shared endpoint or fleet scheduler. Non-Rust callers use
the versioned Unix-socket protocol through a thin adapter.

## Quickest source install

Rust users can install both binaries directly from a checkout:

```sh
cargo install --path crates/remuda --locked
cargo install --path crates/remudad --locked
```

The binaries are placed in Cargo's install `bin` directory. This is the supported path while the
project is a pre-release and no crate version has been published to crates.io.

## GitHub Release preview

Version tags matching `v*.*.*` run the repository release workflow. It builds separate macOS
`aarch64` and `x86_64` archives containing `remuda` and `remudad`, and publishes a SHA-256 file
alongside each archive on the GitHub Release page.

For a published tag, download the archive matching `uname -m`, verify it, and install the two
binaries into a directory on `PATH`:

```sh
curl -fLO https://github.com/yhou0/remuda/releases/download/vX.Y.Z/remuda-vX.Y.Z-aarch64.tar.gz
curl -fLO https://github.com/yhou0/remuda/releases/download/vX.Y.Z/remuda-vX.Y.Z-aarch64.tar.gz.sha256
shasum -a 256 -c remuda-vX.Y.Z-aarch64.tar.gz.sha256
tar -xzf remuda-vX.Y.Z-aarch64.tar.gz
mkdir -p ~/.local/bin
install -m 0755 remuda remudad ~/.local/bin/
```

The current workflow publishes preview archives only. They are not yet Apple Developer ID signed
or notarized, and the archive does not install a launchd service or Tart image. Those are Milestone
C work. Until signing and notarization are added, users should verify the checksum and review the
release source before running the binaries.

The archive name uses `aarch64` for Apple Silicon and `x86_64` for Intel. A future installer should
hide that mapping and manage service ownership; the current preview intentionally leaves those
operations explicit.

## Run a local daemon

With Tart and an approved digest-pinned image available on the same Mac:

```sh
remudad doctor --provider tart
remudad serve --provider tart \
  --state-dir .remuda \
  --socket .remuda/remudad.sock \
  --max-sessions 1
```

Then use `remuda --socket .remuda/remudad.sock ...` from the same host. The public UDS boundary is
deliberately local. SSH forwarding and a central host control plane are deferred because they would
change the trust, authentication, and scheduling contract.

## What a second user still needs

Installation alone is not enough for the physical path. The operator also needs:

- a supported Apple Silicon or Intel Mac and a compatible Tart version;
- the exact image digest and its guest-image contract;
- enough disk for the image and one configured VM;
- a host workspace whose lifetime remains outside VM cleanup;
- a caller that owns retry, cancellation, attach-token storage, and workload protocol policy.

Without Tart, the `remudad --example quickstart` Mock journey is still useful for learning the
protocol and lifecycle, but it does not execute a VM workload.

## Later distribution layers

The order is intentional:

1. GitHub Releases plus checksums for repeatable preview binaries;
2. Apple signing/notarization and a launchd installer for operator use;
3. a Homebrew tap after the archive names, service ownership, and upgrade/rollback behavior stabilize;
4. crates.io publication only for a specific Rust crate with a real supported consumer and an
   explicit compatibility policy; it is not a substitute for Mac runtime distribution.

The repository remains one Cargo workspace while the crates and daemon evolve together. Do not
build an integration around private crate modules. The stable cross-language boundary is the
versioned protocol; an Attacca/Symphony adapter is expected to live at that boundary.

See [the product roadmap](product-scope-and-roadmap.md), [current limitations](limitations.md), and
[the guest-image contract](guest-image-contract-v0.1.md) for the release gates behind these steps.
