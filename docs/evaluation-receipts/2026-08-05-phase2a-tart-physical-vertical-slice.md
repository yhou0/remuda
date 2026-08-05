# Receipt: Phase 2A physical Tart vertical slice

- Date: 2026-08-05
- Scope: one real Remuda Tart session on an Apple Silicon Mac, including guest-agent readiness,
  opaque attach/reconnect, host-mounted workspace read, and terminal cleanup.
- Host: Apple Silicon (`arm64`), macOS 26.4 (25E246).
- Tart: 2.34.0 (`/Users/yin/.local/bin/tart`).
- Image: `ghcr.io/cirruslabs/macos-tahoe-base@sha256:a8e1c8305758643f513fdccdd829c2243687c60791083dea42f73f0b7aeb435c`.
- Provider limits: 300,000 ms finite Tart command timeout; 16 KiB bounded stdout/stderr capture.

## What was exercised

The image was pulled once into Tart's OCI cache. Remuda then ran the public UDS client against a
real `remudad --provider tart` daemon using a temporary state directory, socket, and workspace:

1. `StartSession` cloned the digest-pinned image, launched it headlessly with the declared host
   workspace, and waited for `/usr/bin/true` through `tart exec` before returning the successful
   `booting` response and one-time attach credential.
2. `AttachSession` carried the opaque payload `physical-ready-probe\n` through the Tart Guest
   Agent and `/bin/cat`; the CLI output matched byte-for-byte.
3. A second `AttachSession` with the same attempt and credential carried
   `physical-reconnect-probe\n`, proving reconnect rather than only the first stream.
4. `workspace-read` returned the host fixture `host-mounted-physical-fixture\n` with
   `workspace_authority: host_mounted`.
5. `StopSession` returned `phase: destroyed`; the final `tart list` contained only the cached OCI
   image and no local `remuda-*` VM.

No bearer token or state-file contents were printed. The token was held in an owner-only temporary
file and removed with the temporary harness directory.

Tart created the normal macOS `.Trashes/501` directory inside the caller-owned mounted workspace.
The harness removed that explicit temporary root after the VM was destroyed; Remuda does not delete
or chmod caller-owned workspace roots in normal operation.

## Physical defects found and fixed

The first attach attempt exposed that real `tart list` table rows begin with a `local`/`OCI` source
column. The provider had taken the first token and therefore reported a running VM as NotFound.
The parser now selects the managed `remuda-` token from each row, with a regression test covering
the table shape.

The same run showed that `tart exec -i` can stay alive while the guest agent is still booting and
does not itself constitute attach readiness. The provider now performs a bounded, retrying
`tart exec <vm> /usr/bin/true` handshake during create and attach, and compensates the clone if
readiness cannot be established. A pre-readiness attach is therefore rejected with bounded Tart
stderr instead of returning a dead transport.

## Automated evidence

```text
cargo test -p remudad --test tart_provider_e2e -- --test-threads=1
cargo test: 11 passed

cargo test -p remudad tart::tests -- --test-threads=1
cargo test: 9 passed, 78 filtered out

cargo clippy -p remudad --all-targets -- -D warnings
cargo fmt --all -- --check
```

## Boundary of the claim

This is a successful L3 physical control-plane and transport slice, not the complete production
workload contract. The current Tart adapter still uses `/bin/cat` as its opaque stream bridge; it
does not yet start an arbitrary declared workload, perform guest-side bootstrap delivery, or prove
capacity-one reuse and daemon-restart recovery on physical hardware. Those remain explicit Phase 2
gates. The image must include a running Tart Guest Agent, and first boot can consume several
minutes; the configured timeout is the safety bound.
