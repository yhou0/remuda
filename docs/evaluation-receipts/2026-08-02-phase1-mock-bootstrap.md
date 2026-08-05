# Receipt: Phase 1 Mock bootstrap-secret boundary

- Timestamp (UTC): 2026-08-02T22:47:26Z
- Git state: dirty working tree on top of `b11b6bc`; this receipt covers the local Mock slice
  only and does not claim an L2/L3 physical provider run.
- Build artifact digests: `remudad`
  `sha256:41b148ea2ccb7b599a57ff0e52e7ea20eb7a182ee540261afdbce2e6a7b6f998`;
  `remuda` `sha256:b8dd6fcfca52c915c8419c5308eec6448c83d466eecdec5bce35ddab76922c72`.
- Protocol: v2.0 Hello-first `StartSession` optionally accepts `bootstrap` with a base64 payload.
- Provider: in-process Mock only; no image, Tart binary, VM, or physical guest was used.
- Test layers: L0 core/wire/store validation and L1 public-daemon socket E2E.
- Guarantee ledger: G-08 is advanced to partial; G-09 receives Mock cleanup evidence.

## Implemented boundary

- Bootstrap bytes are non-empty opaque input capped at 32 KiB. The parser rejects malformed
  base64, unsafe guest paths, invalid metadata, and oversized decoded payloads without exposing
  bytes in typed evidence.
- Bootstrap identifiers, expiry, target path, and `pending`/`delivered`/`removed` are the only
  durable or inspectable bootstrap fields. `sessions.v5` is owner-only and migrates v1–v4;
  a v4 attach-token verifier remains unchanged during migration.
- A valid, non-expired payload is retained only in the daemon's in-memory cache. After exact
  provider attach acknowledgement it is passed once to the Mock private-delivery seam; Mock keeps
  only redacted metadata. Delivery state is durably marked before workload bytes are bridged.
- An expired payload is rejected before record creation or provider creation. A pending payload
  after daemon restart fails closed rather than accepting a replacement secret. Delivery failure,
  acknowledgement mismatch, or later attach failure converges through resource cleanup.
- Stop removes the Mock delivery target before provider destruction and durably marks it `removed`.
  Bootstrap payloads are never sent to Tart command argv or ordinary environment variables in
  this slice.

## Executed evidence

```text
rtk proxy cargo test --workspace
rtk cargo clippy --workspace --all-targets -- -D warnings
rtk git diff --check
```

Result: 108 tests passed; clippy reported no warnings and the diff check passed.

Coverage includes a public-daemon flow from bootstrap start through pending inspection, authenticated
attach, delivered inspection, explicit stop, removed inspection, and durable-store marker absence.
It also includes expired-admission rejection with no durable session, a wire bound/redaction test,
workspace-overlap rejection before delivery, v4-to-v5 verifier preservation, injected Mock
delivery failure and wrong-acknowledgement cleanup, and restart with an absent in-memory payload
failing closed.

## Explicitly not claimed

This does not write a guest `0600` file, establish a Tart guest-private channel, or scan a
physical VM, image, guest process list, host argv/environment, or daemon logs for a seeded marker.
Those require the controllable guest fixture and physical Phase 2B evidence. The Mock seam proves
the protocol, redaction, persistence, expiry, restart, and cleanup boundaries only.
