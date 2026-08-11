# Private launch descriptor plan

Status: active — LD-01 through LD-04 implemented at L0; LD-05 has fake-relay and fake-Tart L2
bootstrap evidence, while physical guest composition remains open

## User guarantee

A physical guest launcher learns the exact session and attempt identity before it reports readiness,
starts the declared workload without a shell, and receives private bootstrap material without placing
it in public argv, ordinary environment, logs, durable state, the workspace, or the reusable image.

Must never happen:

- a workload guesses or hard-codes identity;
- descriptor bytes are interpreted as application input;
- unknown fields, oversized frames, expired bootstrap, or wrong identity start a workload;
- a descriptor is replayed for another session or retained after terminal cleanup.

## Accepted transport

The Tart provider invokes a fixed trusted image entrypoint:

```text
/usr/local/libexec/remuda-relay bootstrap
```

It sends one provider-private frame on stdin:

```text
4-byte big-endian length | canonical JSON descriptor
```

The relay consumes exactly that frame before any opaque workload stream exists. It creates an
owner-only per-session directory, validates identity and expiry, starts the descriptor's workload
argv directly, and returns one bounded acknowledgement. Later attachments use the relay's stable
session endpoint rather than starting the workload again.

This choice keeps the declared workload argv and secrets out of the host process list and avoids an
ordinary environment map. The fixed relay binary and literal `bootstrap` verb are provider-private
implementation details, not public workload argv.

## Proposed descriptor v1

```json
{
  "descriptor_version": 1,
  "session_id": "ses_...",
  "attempt_id": "att-...",
  "image_digest": "sha256:...",
  "created_at_epoch_ms": 0,
  "expires_at_epoch_ms": 0,
  "guest_workspace": "/Users/admin/remuda",
  "relay_identity": "relay-ses_example",
  "attach_token_hash": "sha256 verifier only",
  "workload": {
    "argv": ["/usr/local/bin/remuda-fixture", "--serve"]
  },
  "bootstrap": {
    "id": "bootstrap-reference-only",
    "expires_at_epoch_ms": 0,
    "target": "/private/remuda/session/bootstrap",
    "bytes_base64": "..."
  },
  "relay": {
    "protocol_version": 1,
    "maximum_frame_bytes": 65536
  }
}
```

Schema decisions:

- JSON objects are closed and nesting remains bounded;
- descriptor JSON is canonical (no whitespace, alternative key order, or trailing bytes) and has
  at most 16 object/array levels;
- descriptor bytes are capped independently from the public control frame;
- workload bounds reuse `WorkloadSpec` exactly;
- `session_id`, `attempt_id`, image digest, workspace, relay identity, and relay version are non-secret but integrity-
  sensitive;
- `relay_identity` is the bounded immutable durable identity echoed by the no-side-effect relay
  inspection response; it is private descriptor data rather than public argv/environment;
- `attach_token_hash` is the fixed 32-byte SHA-256 verifier of the bearer credential, never the
  bearer itself; a later relay attach frame can present the raw token privately for guest-side
  verification without putting it in durable state, argv, or ordinary environment;
- bootstrap bytes remain optional, bounded, expiring, non-debuggable, and non-persistent on the host;
- no arbitrary environment, shell string, host path, service list, or callback URL is accepted in v1;
- future optional fields require a descriptor minor-version compatibility rule.

## Lifecycle

1. Daemon validates and durably accepts the public session request.
2. Tart provider creates/boots the VM and verifies guest-agent readiness.
3. Provider opens the fixed relay bootstrap entrypoint.
4. Provider writes the descriptor frame and half-closes the descriptor input direction.
5. Relay validates descriptor, creates mode-0700 session directory and mode-0600 private files.
6. Relay starts the declared argv directly and verifies the child/relay identity handshake.
7. Relay returns `REMUDA_RELAY_READY v1 <session> <attempt>` and begins listening on its stable
   per-session endpoint.
8. Provider records relay-ready evidence before `AttachSession` can expose workload bytes.
9. Stop closes the child, removes private files/socket/directory, and returns terminal evidence.

## Error model

| Failure | Class | Retry rule | Cleanup |
|---|---|---|---|
| malformed/unknown/oversized descriptor | author-actionable or protocol-incompatible | no identical blind retry | no child; remove partial directory |
| expired bootstrap | author-actionable | caller must mint a new attempt/bootstrap | no child |
| guest relay absent or incompatible | capability-unsatisfiable | replace image | VM compensated |
| relay acknowledgement timeout | transient infrastructure | same attempt may reconcile before retry | terminate bootstrap transport; inspect relay |
| wrong acknowledgement identity | transient/security boundary | do not expose bytes | stop relay/VM and record evidence |
| private file permission failure | transient infrastructure | retry only after cleanup evidence | remove partial file/directory |
| child exits before ready | terminal workload or image error | new attempt after diagnosis | retain bounded exit evidence; cleanup |

## Implementation slices

1. ADR and canonical descriptor fixtures. **Implemented:** [ADR 0003](../../../adr/0003-private-launch-descriptor.md)
   accepts the transport and the 65,536-byte private payload cap. Canonical fixtures remain LD-03.
2. Core validation types with redacted Debug implementations. **Implemented at L0:**
   `LaunchDescriptor`/`RelayDescriptor` reject unsupported version, image, timestamp, and relay
   bounds; private diagnostics redact descriptor, bootstrap, and workload contents.
3. Provider-private encoder/decoder and bounded frame reader. **Implemented at L0:** the daemon
   owns closed canonical JSON conversion, strict base64 bootstrap conversion, 4-byte big-endian
   framing, a 65,536-byte payload cap, attach-token-verifier encoding, and a reader that consumes
   exactly one prelude.
4. Fake relay process proving exact prelude consumption and byte separation. **Implemented at L2:**
   an independent Unix-socket relay receives one frame, observes host input half-close, and must
   return the exact bounded session/attempt acknowledgement before application bytes are exposed.
5. Tart provider composition and compensation. **Implemented at fake-Tart L2 for bootstrap and
   attach admission:**
   after guest-agent readiness, Tart invokes only the fixed relay bootstrap entrypoint, sends the
   private descriptor over piped stdin, closes that stdin, requires the exact acknowledgement, and
   retains only a relay-child cleanup handle. The daemon persists `starting` before create and
   `ready` only when Tart reports the acknowledgement. A declared attach invokes only the fixed
   relay `attach` entrypoint, sends its bounded private raw-bearer proof on stdin, and requires an
   exact session/attempt acknowledgement before bridging application bytes. Guest-side verification,
   stable relay endpoint/reconnect, injected cleanup failure, and physical proof remain open.
6. Physical image implementation and seeded-secret scan.

## Required tests

The load-bearing cases are LD-001 through LD-016 in the
[test catalog](../06-quality/test-case-catalog.md). At minimum they cover canonical round-trip,
unknown fields, every bound, truncation, expiry, wrong identity, descriptor/application byte
separation, argv preservation, Debug/log redaction, permissions, replay, and cleanup.

### Current evidence (2026-08-11)

- L0: `cargo test -p remuda-core` covers descriptor construction/bounds/expiry and diagnostic
  redaction; see the [current L0 receipt](../../../evaluation-receipts/2026-08-11-r1-launch-descriptor-l0.md).
- L0: `cargo test -p remudad launch_descriptor` covers canonical descriptor round-trip, unknown
  fields, nesting, malformed/truncated/oversized frames, split reads, bootstrap base64, and
  preservation of the first application byte after the prelude; see the
  [codec receipt](../../../evaluation-receipts/2026-08-11-r1-launch-descriptor-codec-l0.md).
- L2 fake relay: `cargo test -p remudad relay_bootstrap` covers descriptor delivery, input
  half-close, exact acknowledgement, acknowledgment failures, and post-ack application-byte
  preservation; see the [relay receipt](../../../evaluation-receipts/2026-08-11-r1-relay-bootstrap-l2.md).
- L2 fake Tart: declared Tart create uses the fixed `/usr/local/libexec/remuda-relay bootstrap`
  command, receives the exact relay acknowledgement, and causes durable `starting`/`ready`
  transitions. Declared attach uses the separate fixed `attach` entrypoint and its exact private
  acknowledgement before byte bridging; see the [private attach receipt](../../../evaluation-receipts/2026-08-11-gr03-private-relay-attach-l2.md).
- Not yet claimed: guest-side bearer verification, physical guest proof, stable relay-endpoint attachment, replay/reconnect
  semantics, injected cleanup failures, or L3 evidence.

## Acceptance gate

- fake and physical guests obtain identity only from the private descriptor;
- process argv/environment scans contain no descriptor/bootstrap bytes;
- the first application byte is unchanged after descriptor and acknowledgement consumption;
- all partial failures leave no workload process or private file;
- the guest contract, threat model, protocol plan, and physical receipt agree on the same v1 schema.
