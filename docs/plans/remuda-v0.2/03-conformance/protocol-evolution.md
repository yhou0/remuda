# Protocol evolution plan

Status: started — v2.0 closed Hello identity and public corpus baseline are implemented; future
minor/capability evolution remains planned

## Goals

- let consumers determine compatibility before side effects;
- add the minimum fields needed for restart-safe workloads and exact recovery;
- avoid Attacca-specific protocol vocabulary;
- provide a deprecation window before removing a supported capability.

## Required v2 additions

| Addition | Purpose | Compatibility rule |
|---|---|---|
| Hello build artifact digest | bind runtime to deployed binary | required in the current closed v2.0 Hello success body; future shape changes require minor negotiation |
| Hello capability IDs | feature-level compatibility | consumer requests required set; missing set rejects before work |
| exact InspectSessions filter | bounded recovery by attempt/idempotency/session | optional closed filter object; unfiltered legacy form remains bounded |
| pagination cursor | prevent response-limit failure during recovery | opaque cursor, stable only for declared snapshot semantics |
| workload/relay summary in inspect | prove immutable launch and current relay observation | no secret/argv echo unless explicitly safe and bounded |
| terminal cleanup evidence | let consumer order external cleanup | bounded structured flags, not log text |

## Current v2.0 baseline (2026-08-11)

The public v2.0 corpus freezes a closed Hello success body: negotiated `2.0`, the four configured
limits, the ordered current operation list, and a non-secret build identity. The reference client
rejects a generic success envelope that omits or changes any of those fields. An incompatible
initial Hello is likewise a public fixture and the real daemon-process runner proves it returns
typed `protocol_incompatible` before any durable session allocation.

This is deliberately a closed v2.0 schema, not an assertion that unknown fields are safe today.
Any semantic field addition must first define the next negotiated minor's absence/unknown-field
behavior, add old/new corpus fixtures, and update the independent-client gate before it is
advertised. Corpus-only additions that do not alter v2.0 semantics may retain manifest schema 1,
but must add a SHA-256-pinned fixture, decoder validation, and a receipt describing the matrix
change.

Provider-private launch descriptor and guest relay protocols are separately versioned. Their fields
do not automatically become public v2 request fields.

## Capability naming

Recommended form:

```text
session.lifecycle.v1
session.lookup_exact.v1
workload.declared.v1
workload.stable_attach.v1
workspace.host_mounted_read.v1
bootstrap.private_descriptor.v1
provider.tart.v1
```

Rules:

- capability IDs describe observable guarantees, not crate functions;
- a capability is advertised only when the configured provider/image path can execute it;
- aliases and “nearest capability” matching are forbidden;
- removing/changing semantics requires a new capability version;
- provider-specific IDs are allowed only for genuinely provider-specific operations/evidence.

## Version policy

- protocol major changes framing or required field semantics;
- negotiated minor adds optional request/response fields with defined absence behavior;
- capability version changes observable behavior independently from transport minor version;
- the previous preview's supported protocol/capability set remains accepted for one documented
  preview window unless a security issue requires removal;
- security removal publishes a migration and explicit typed rejection.

## Pagination and exact lookup

- exact filters accept one of session ID, attempt ID, or idempotency key;
- combining filters requires all to match the same record;
- zero results is a successful explicit absence, not infrastructure failure;
- multiple matches for unique identities is a daemon integrity error;
- unfiltered listing has a fixed page limit and opaque cursor;
- cursor invalidation is typed and never interpreted as absence;
- response-loss recovery prefers identical StartSession replay, then exact lookup.

## Security and bounds

- Hello/Doctor build evidence contains digest/version, never host secrets or paths beyond approved
  diagnostics;
- inspect never returns attach token, bootstrap bytes, private guest path contents, or broker grants;
- all new strings/arrays/pages use declared maxima;
- cursor is opaque and integrity-protected or server-validated;
- unknown capability requirements reject before admission/provider work.

## Tests and release gate

- old-client/new-daemon and new-client/old-daemon fixture pairs;
- missing required capability before side effects;
- unknown optional response fields tolerated only at negotiated minor;
- exact filter zero/one/integrity-error cases;
- pagination response bounds and cursor invalidation;
- build digest mismatch in Attacca rollout preflight;
- capability misadvertisement controlled negative against an incomplete provider/image.

No protocol addition closes until the conformance corpus, compatibility text, reference client, and
independent client agree.
