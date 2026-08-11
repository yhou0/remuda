# Remuda guest-image contract v0.1

Status: argument validation and readiness parsing are implemented at the fake-provider boundary;
the pre-readiness identity channel, restart-safe guest relay, physical image publication, and L3
receipt are still release gates.

This contract is the smallest image-side promise needed for a declared Remuda workload. It is not
a general-purpose agent image, remote shell, or image-building specification. A Tart image may
contain additional tools, but the following behavior must remain stable for the image digest that a
caller selects.

## Image and host assumptions

- The caller supplies an immutable image reference in `REFERENCE@sha256:<64 lowercase hex>` form.
- The host runs macOS with Tart installed and has enough disk for the image plus one configured VM.
- The image boots with a working Tart guest agent.
- The image establishes the provider-returned guest working directory (currently
  `/Users/admin/remuda`).
- A host workspace, when requested, is mounted by Tart with `--dir`; the guest workload owns writes
  inside that mount, while the host-side descriptor-safe workspace API remains the authority for
  reads.

## Workload declaration

The caller declares one shell-free argument vector:

```json
{
  "workload": {
    "argv": [
      "/usr/local/bin/remuda-fixture",
      "--mode",
      "echo"
    ]
  }
}
```

The vector is passed directly to `tart exec -i <vm> ...`. Remuda does not invoke a shell, expand
variables, interpret quoting, or accept a workload environment map. The current bounds are 128
arguments, 4096 bytes per argument, and 32 KiB total argument bytes. Empty arguments and NUL/control
bytes are rejected before provider side effects.

The omitted `workload` form is retained only for the v0.1 compatibility canary, which uses
`/bin/cat`. A physical v0.2 image must use an explicit declared workload.

## Readiness handshake

The declared workload must write exactly one UTF-8 line to stdout before any application bytes:

```text
REMUDA_READY v1 <session_id> <attempt_id>\n
```

The IDs are opaque strings and must not be guessed, shortened, or normalized. Remuda consumes this
one line inside the provider adapter and exposes the stream to the caller only after both IDs match
the durable request. The readiness line is not forwarded as workload output.

The current contract still needs one correction before it can be implemented by a real image:
public argv and ordinary environment intentionally do not carry these IDs, while the current
bootstrap seam runs only after readiness. A fake executable can hard-code fixture IDs, but a
physical workload cannot. The next contract revision must define a bounded, versioned,
provider-private launch descriptor delivered before readiness through an owner-only guest file or
private prelude. It must contain the exact session and attempt identity, may carry only explicitly
bounded private launch coordinates, and must be removed during cleanup. This descriptor is not a
new public workload environment map.

If the workload closes, emits a malformed line, emits the wrong session/attempt, or stays silent
past the configured command timeout, the attach fails as transient provider infrastructure and the
daemon's normal compensation path cleans up the session. No caller bytes are forwarded before the
acknowledgement.

After the readiness line, stdout and stdin are an opaque duplex stream. Remuda does not interpret
JSON-RPC, agent turns, terminal control bytes, or application framing. A workload may echo bytes,
serve a small JSON-RPC protocol, or run a long-lived agent process; the protocol and liveness owner
remain with the caller. The physical image must expose that stream through a guest-resident
single-workload relay: reopening an attachment reconnects to the same process and never starts a
second workload for the same attempt.

## Bootstrap and workspace boundaries

An optional bootstrap payload is delivered through a provider-private channel after readiness. Its
bytes must never appear in argv, ordinary environment variables, daemon logs, durable state, the
host workspace, or the reusable image. The target is outside the guest workspace and is removed on
cleanup. The current physical `0600` delivery and seeded-marker scan are not yet closed.

The workload result should be written into the declared host-mounted workspace. A release receipt
must prove that the guest can write the result, the caller can read it through the bounded workspace
API, stopping the session does not delete the host workspace, and a second capacity-one run can
start after cleanup.

## Contract test fixture

The L2 provider fixture should implement this minimal behavior:

1. emit the exact readiness line;
2. echo or serve one deterministic request over the opaque stream;
3. write a small result file below the mounted workspace;
4. remain alive until the caller closes or stops the session;
5. exit without retaining bootstrap bytes.

The first physical image that satisfies this contract should be published by digest alongside the
Remuda release receipt. Until then, the repository's Mock path and fake Tart tests prove only argv
and parser shape; they do not prove identity delivery, relay reattachment, daemon restart, or a real
guest image. The contract-repair sequence is tracked in the
[Attacca integration plan](attacca-integration-plan.md#phase-0--make-the-remuda-workload-contract-physically-possible).
