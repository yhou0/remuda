# Tart guest image and fixture plan

Status: started — IMG-02 fixture source implemented at L0; image recipe/build and physical proof
remain planned. Current host preflight (2026-08-11) finds Tart healthy but only 29 GiB free beside
a 50 GiB cached base image, so no safe clone/build is authorized on this volume.

## Goal

Produce one reproducible, digest-pinned Tart image that implements the Remuda guest relay contract
and one deterministic workload fixture. The image is release evidence, not an undocumented personal
machine snapshot.

## Image contents

Required:

- supported macOS base and architecture metadata;
- working Tart guest agent;
- fixed `/usr/local/libexec/remuda-relay` binary and version command;
- dedicated relay user/group where feasible;
- owner-only `/private/var/run/remuda` root prepared at boot;
- deterministic `remuda-fixture` workload;
- no baked session descriptor, bootstrap token, attach token, broker credential, or workspace data;
- manifest containing relay protocol version, image source revision, build tool versions, and
  supported host/Tart range.

Not required for the first fixture:

- Xcode or iOS simulator payload;
- Attacca/Codex credentials;
- arbitrary package installation;
- general SSH server or remote shell;
- isolated workspace export.

The first physical fixture should stay small enough to rebuild and cache routinely. A later Attacca
canary image may layer Codex/Xcode requirements on the proven relay contract.

### Current physical capacity gate (2026-08-11)

The host is arm64 macOS with Tart 2.34.0 and its provider Doctor passes. Its only cached candidate
is `ghcr.io/cirruslabs/macos-tahoe-base@sha256:a8e1…b435c`, reported by Tart as 50 GiB; the active
volume has 29 GiB free (97% used). A clone or image build can therefore exhaust the volume and is
not attempted. Continue physical IMG/PT work only after an operator supplies enough dedicated
space or approves a compatible, smaller digest-pinned base image. This is a capacity observation,
not an image compatibility or workload success claim.

## Deterministic fixture workload

The fixture accepts no secrets and implements a tiny length-framed request protocol:

| Request | Response/effect |
|---|---|
| `PING` | `PONG` with process-start nonce |
| `ECHO <bytes>` | identical bytes |
| `WRITE <relative-path> <bytes>` | writes below mounted workspace and returns SHA-256 |
| `IDENTITY` | returns non-secret session/attempt received from relay |
| `SILENCE <ms>` | remains healthy and silent for bounded duration |
| `EXIT <code>` | exits deterministically after flushing evidence |

The process-start nonce is stable for the child lifetime and changes on relaunch. Reconnect tests use
it to prove they reached the same process.

### Current L0 fixture protocol (2026-08-11)

`remuda-fixture` now provides the source implementation only. Each stdin/stdout message is a
non-empty four-byte unsigned-big-endian length followed by at most 65,536 payload bytes. Requests
are ASCII command prefixes with NUL-separated opaque fields: `PING`, `ECHO\0<bytes>`,
`WRITE\0<relative-path>\0<bytes>`, `IDENTITY`, `SILENCE\0<milliseconds>`, and `EXIT\0<status>`.
`PING` returns `PONG\0<nonce>`; `ECHO` returns bytes exactly; `WRITE` returns a SHA-256 only after
confined file sync; and `EXIT` acknowledges then exits with the requested `0..=255` status. The
fixture rejects empty/oversized frames, unsafe relative paths, symlinked workspace entries, absent
workspace authority, and silence over 10 seconds. It performs no network or credential work.
Its real binary is also exercised as a child process: two PING frames prove a stable nonce, the
configured non-secret identity is returned exactly, and an acknowledged EXIT produces its exact
process status.

This is not an image claim: no guest relay integration, image digest, Tart build, or physical
reconnect proof is yet supplied.

## Build and publication workflow

1. Validate source tree and dependency checksums.
2. Build relay and fixture for the guest architecture.
3. Install into a clean image builder VM.
4. Remove build credentials, caches, shell history, temporary files, and prior session roots.
5. Run offline image scan for forbidden markers and private paths.
6. Push or export under an immutable digest according to Tart licensing/distribution constraints.
7. Record recipe revision, resulting digest, base identity, size, and supported versions.
8. Pull on the canary host by digest and run Doctor before allocation.

If unrestricted image redistribution is not legally or operationally acceptable, publish the recipe,
checksums, verifier, and build receipt. Do not substitute a mutable private tag in public docs.

## Image compatibility manifest

Required readback fields:

- manifest schema version;
- relay protocol major/minor;
- fixture protocol version;
- guest OS/architecture;
- image recipe commit;
- expected guest workspace root;
- maximum descriptor and relay frame sizes;
- supported features such as `stable_attach_v1`, `private_descriptor_v1`, and
  `workspace_mount_v1`.

Doctor compares these facts with daemon capabilities before clone whenever the registry/image format
allows it, and always before workload launch.

## Tests

- image manifest parser and compatibility mismatch;
- relay binary missing, wrong architecture, wrong permissions, or wrong version;
- no session files in reusable image;
- fixture nonce stability across reconnect and change across new attempt;
- workspace path confinement and symlink rejection;
- seeded-secret scans before build, after build, during session, and after cleanup;
- reproducibility comparison or documented non-determinism inventory.

## Acceptance gate

- recipe and fixture source are public in the repository;
- image identity is immutable and Doctor reports exact compatibility;
- clean image contains zero forbidden markers/private session files;
- the fixture supplies every physical test behavior without a network dependency;
- another supported Mac can obtain/build and verify the same contract from documentation.
