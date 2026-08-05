# Receipt: Phase 2A Tart physical-host preflight and control plane

- Date: 2026-08-03
- Scope: physical-host Tart installation, inventory, and public UDS `Doctor` path only.
  No VM, image, workspace mount, guest transport, or bootstrap channel was created.
- Host: Apple Silicon (`arm64`), macOS 26.4 (25E246), Xcode 26.6 (17F113).
- Tart: 2.34.0, installed from Tart's official release archive and checked against the
  matching published SHA-256 manifest before installation.

## Commands and evidence

The direct provider preflight completed:

```text
cargo run -p remudad -- doctor --provider tart
tart --version: ok — 2.34.0
tart list: ok —
```

The public control-plane path was then exercised with a real Tart-provider daemon, an
isolated temporary state directory, a temporary UDS socket, and the public client:

```text
cargo run -p remudad -- serve --provider tart \
  --state-dir /private/tmp/remuda-tart-doctor.XXXXXXXX/state \
  --socket /private/tmp/remuda-tart-doctor.XXXXXXXX/remudad.sock \
  --max-sessions 1
cargo run -p remuda -- \
  --socket /private/tmp/remuda-tart-doctor.XXXXXXXX/remudad.sock doctor
```

The negotiated v2 response was successful and contained exactly two non-secret checks:

```json
{
  "ok": true,
  "body": {
    "checks": [
      {"name": "tart --version", "passed": true, "evidence": "2.34.0\\n"},
      {"name": "tart list", "passed": true, "evidence": "\\n"}
    ]
  }
}
```

`tart list` returned no managed or unmanaged VM entries. The daemon was interrupted after
the successful request, and its temporary socket and state directory were removed.

The initial host disk preflight found 33,779,628 KiB free (about 32.2 GiB) on the volume
containing Tart data. That was not enough safe headroom for the documented roughly 25 GB base
image download plus a clone, writable guest disk, and the capacity-one cleanup/reuse evidence.

## Retried physical image and lifecycle evidence

After storage was freed, the host had 47,079,884 KiB free (about 44.9 GiB). Remote manifest
metadata for the official Tahoe base image reported 96 compressed layers totaling
27,118,367,915 bytes (about 25.3 GiB), a 50,000,000,000-byte virtual disk, and this immutable
manifest reference:

```text
ghcr.io/cirruslabs/macos-tahoe-base@sha256:a8e1c8305758643f513fdccdd829c2243687c60791083dea42f73f0b7aeb435c
```

The first real public `StartSession` attempt used that digest, a real capacity-one Tart provider,
and its maximum permitted 300,000 ms finite-command timeout. It failed closed with:

```text
v2 StartSession failed: operation_failed: tart clone timed out after 300000 ms
```

The resulting durable record was `destroyed`; `tart list` was empty and disk space did not
decrease. This proves the timeout compensation path on physical Tart, but it does not prove a
successful Remuda physical create.

To distinguish network latency from image or virtualization failure, the same fixed reference was
then pulled once into the explicit temporary VM `remuda-prewarm-tahoe-20260803`. Tart completed
the 27.1 GB compressed download successfully. The direct physical lifecycle was observed as:

```text
tart clone DIGEST remuda-prewarm-tahoe-20260803  # success
tart run --no-graphics remuda-prewarm-tahoe-20260803
tart list                                        # state: running
tart stop remuda-prewarm-tahoe-20260803          # success
tart list                                        # state: stopped
tart delete remuda-prewarm-tahoe-20260803        # success
```

Tart also retained an OCI cache for the pulled digest, so that explicitly identified cache was
deleted too. Final verification returned an empty `tart list`, no matching `tart run` process,
and 46,722,920 KiB free (about 44.6 GiB).

## Boundary and next gate

This is an L3 **preflight, direct Tart lifecycle, and physical timeout-compensation** result; it
is not a successful Phase 2A Remuda VM-lifecycle pass. The image is valid and physically boots,
and the daemon does not strand a clone when the configured finite command times out. However, the
current 300-second upper bound is too short for the first remote pull on this host, while retaining
the image locally leaves only about 14 GiB and is not safe for a second capacity-one clone.

It does not establish successful Remuda physical create, image capability matching, boot
readiness, capacity-one reuse, restart reconciliation, workspace safety, or bootstrap secrecy in
a guest. The next decision is to either provision a host with enough space to retain the base
image and one clone, or deliberately revise the 300-second command-timeout policy and its
contract, tests, and documentation before retrying the public successful-create path.
