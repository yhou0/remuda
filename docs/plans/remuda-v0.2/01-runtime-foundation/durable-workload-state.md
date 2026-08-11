# Durable workload state plan

Status: active — DS-01/DS-02 have L1 v6 encoding, compatibility migration, and declared-admission
evidence; relay/restart reconciliation and provider reconstruction remain open

## User guarantee

An accepted declared workload remains the same immutable workload across idempotent replay, daemon
restart, inspection, reattachment, and cleanup. A restart never converts it to the legacy `/bin/cat`
transport or starts a second workload.

## Original defect and remaining boundary

The request fingerprint includes the workload, but earlier implementation held normalized argv only
in `TartProvider.workloads`; provider memory was a hidden second authority and disappeared on
restart. Tart attachment now receives the durable launch record from the daemon and the provider
map has been removed. Declared attachment calls only the fixed relay entrypoint rather than
re-executing durable workload argv. The remaining boundary is production relay lifecycle,
including persistent endpoint and restart reconciliation semantics.

## Proposed `sessions.v6` additions

Persist only non-secret immutable launch facts:

| Field | Type/bound | Purpose |
|---|---|---|
| workload kind | `legacy_cat` or `declared_v1` | prevents implicit reinterpretation |
| workload argv | existing WorkloadSpec bounds | exact shell-free launch contract |
| descriptor version | positive bounded integer | compatibility and fingerprint |
| relay protocol version | positive bounded integer | attach/recovery compatibility |
| relay identity | bounded non-secret opaque ID | provider inspection/reconciliation |
| image digest | existing immutable digest | recovery comparison |
| guest workspace identity | existing absolute guest path | mount/readback comparison |
| launch status | `not_started`, `starting`, `ready`, `terminal` | durable recovery decision |
| last relay observation | bounded redacted metadata | diagnostics, never liveness authority alone |

Do not persist descriptor bootstrap bytes, attach bearer token, broker tokens, session grants, raw
stdio, or guest private file contents.

## Migration rules

| Source | Migration result |
|---|---|
| v1-v4 | existing record semantics preserved; durable launch remains absent (`None`, meaning legacy); no relay claimed |
| v5 record created without workload field | durable launch remains absent (`None`, meaning legacy); fingerprint preserved by version-aware comparison |
| released v5 record whose fingerprint declares a workload | fail closed; never parse argv from fingerprint text |
| explicitly marked `sessions.v5t` transitional record | migrate only when its v6-shaped structured durable launch is `declared_v1` and its fingerprint declares a workload; never reconstruct argv from the fingerprint |
| malformed/oversized v6 workload | startup fails closed before provider reconciliation/admission |

Because a released v5 record may contain a request fingerprint with a workload line but lacks
durable argv/relay facts, its decoder detects that declared-workload condition only to reject
migration. It does not split or reconstruct argv. The one supported compatibility source is the
distinct `sessions.v5t` marker: it must already contain closed structured durable-launch facts and
is covered by a frozen fixture checksum.

## Write ordering

1. Persist Accepted with immutable workload and descriptor/relay versions. **Implemented for a
   declared v0.2 workload:** the provider must first declare its immutable guest workspace, then
   the daemon persists exact argv, versions, relay identity, workspace, and `not_started` before
   `create` can run.
2. Persist Provisioning before provider side effects.
3. Persist provider resource identity immediately after create evidence.
4. Persist relay `starting` before bootstrap transport. **Implemented for declared admission.**
5. Persist relay `ready` only after exact acknowledgement. **Implemented for a provider that
   reports fixed relay bootstrap acknowledgement; the Mock provider correctly leaves status at
   `starting`.**
6. Persist Stopping before child/relay/VM cleanup.
7. Persist terminal only after relay and provider absence evidence.

Every failed save preserves the previous durable phase and invokes only the compensation valid for
that phase. A provider or guest observation never overwrites immutable workload fields.

## Exact lookup and replay

- identical StartSession replay compares structured immutable fields plus the canonical fingerprint;
- exact lookup supports attempt ID and idempotency key, with at most one result for either identity;
- conflicting keys return author-actionable error before provider work;
- lookup is bounded and does not require returning every record;
- a terminal record remains lookupable for the compatibility window;
- session ID remains daemon-generated and is never reconstructed by Attacca.

## Restart decisions

| Durable state | Provider/relay evidence | Decision |
|---|---|---|
| Accepted | no VM/relay | continue or stop without provider cleanup |
| Provisioning/Booting | VM present, relay absent | resume bounded launch or compensate according to recorded side effects |
| relay starting | matching relay ready | persist ready; do not start another child |
| relay starting | relay absent/unknown | inspect once, then compensate; do not replay launch blindly |
| Running | matching relay/workload alive | retain and allow reattach |
| Running | VM exists, relay absent | fail/stop with workload-loss evidence; never start replacement in same attempt |
| Stopping | any partial presence | resume idempotent cleanup |
| terminal | provider resource unexpectedly present | report orphan conflict; janitor uses exact immutable fence |

## Implementation slices

1. v6 types and canonical encoding with fixture checksums. **Implemented at L1:** `DurableLaunch`
   distinguishes explicit `legacy_cat` from exact `declared_v1` argv and bounds non-secret relay
   identity/version/workspace/status facts; v6 hex-encodes argv boundaries rather than parsing a
   fingerprint. Frozen v1-v5 source fixtures have SHA-256 assertions; a published external v6
   fixture checksum remains open.
2. structured immutable launch fields in `SessionRecord`. **Implemented at L1:** current records
   round-trip the optional durable launch; declared workloads persist their exact argv and
   pre-creation workspace contract at Accepted. Every legacy decoder sets `durable_launch: None`,
   which means legacy semantics and never an implicit declared workload.
3. v1-v5 migration and explicit transitional fixture. **Implemented at L1:** released v1-v5
   shapes without a declared workload migrate directly to v6 without inventing workload facts. A
   released v5 fingerprint that declares a workload fails closed, while the distinct `sessions.v5t`
   marker accepts only a frozen, v6-shaped `declared_v1` launch record and never parses argv from
   that fingerprint. The file store fsyncs its temporary file and parent directory after rename; a
   leftover v6 temporary file recovers
   from the v5 source, while a committed v6 target wins over old sources and removes an uncommitted
   stale temporary on open.
4. exact lookup indexes/API. **In progress at L1:** file decode rejects duplicate session,
   attempt, or idempotency identities instead of selecting an arbitrary record; both file and
   memory stores reject mutation of attempt, idempotency key, request fingerprint, workspace
   authority, or durable launch facts. The daemon now queries session, attempt, and idempotency
   identity through the store boundary. Even compatibility stores that use the trait defaults now reject an
   ambiguous exact lookup. Native durable attempt/idempotency indexes and a bounded public lookup
   API remain open.
5. crash injection at every save edge. **Started at L1:** a test-only failure before temporary-file
   creation leaves the old committed target and no temporary; a pre-rename failure leaves that old
   target authoritative and discards its temporary, while a post-rename/parent-sync failure proves
   reopening adopts the committed v6 target even when the save caller received an error. A daemon-level post-commit `Provisioning` error creates no provider resource
   and reconciles to `Failed` after restart; an equivalent `Booting` error compensates its created
   provider resource to `Destroyed`; a committed `Stopping` error resumes cleanup after restart.
   A committed `Destroyed` error stays terminal without repeated cleanup after restart. Pre-write
   coverage is present for Provisioning, declared Booting, Stopping, provider deletion before
   terminal save, and committed Destroyed errors; operating-system fault and multi-writer matrices
   remain open.
6. provider reconstruction from record, deleting `TartProvider.workloads` as authority.
   **Implemented at L1 for Tart attachment:** the daemon passes the durable launch to the provider,
   which validates the durable workspace before invoking Tart. Declared attach now uses only the
   fixed relay entrypoint. A declared restart now requires exact relay inspection evidence before
   retaining the VM; guest-side physical inspection and reattachment are still GR-04 work.

## Required tests

DS-001 through DS-024 cover encoding, bounds, every migration source, idempotent replay, conflict,
lookup, save failures, restart decisions, and the controlled negative that would otherwise fall back
to `/bin/cat`.

### Current evidence (2026-08-11)

- L0: `cargo test -p remuda-core workload` validates durable launch bounds and preserves the
  explicit workload kind without fingerprint parsing.
- L1: `cargo test -p remudad store::file` covers v6 round-trips for non-ASCII metadata and exact
  declared argv, plus v1-v5 source migrations into owner-only `sessions.v6`; a v5 record retains
  `durable_launch: None` and its attach verifier. A v5 fingerprint that declares a workload is
  rejected without parsing its argv. The frozen, explicit `sessions.v5t` fixture alone carries
  structured `declared_v1` launch facts and migrates without fingerprint argv parsing. It also covers interrupted pre-rename migration recovery,
  committed-v6 precedence, stale-temporary removal on restart, and recovery from a simulated
  pre-write, pre-rename, or post-rename persistence failure.
- L1: `cargo test --workspace` passes 200 tests across 22 suites after the store migration,
  fixture freeze, exact-query boundary, and declared-admission work.
- L1: file and memory stores reject corrupt/duplicate immutable identities and refuse
  immutable-field changes through `save`, so later exact lookup cannot inherit ambiguous or
  rewritten records. Compatibility stores using default session/attempt/idempotency lookup also
  fail closed when their `all` result is ambiguous.
- L1: StartSession replay/conflict asks the store for exact attempt and idempotency identities before
  capacity enumeration and rejects a reused attempt under a different idempotency key before provider
  side effects; stop, attach, and workspace authority operations ask it for the exact session ID.
  Compatibility test stores retain correct default implementations; a durable idempotency/attempt
  index is not claimed.
- L1: a store that commits the `Provisioning` record but reports failure causes no provider create;
  after daemon restart, reconciliation marks the resource-absent record `Failed` and frees capacity.
- L1: the same committed-then-error Provisioning path is exercised through an actual reopened
  `FileSessionStore`, not only memory; it remains resource-absent and reconciles to `Failed` without
  any provider create.
- L1: a store that commits `Booting` then reports failure triggers normal compensation, leaving no
  provider resource and a durable `Destroyed` record.
- L1: a committed declared `Booting` record in a reopened `FileSessionStore` fails closed on the
  absent Mock relay inspection, compensates its existing provider resource, and ends `Destroyed`.
- L1: a store that commits `Stopping` then reports failure leaves the provider untouched for the
  caller, but restart reconciliation observes the durable cleanup intent and provider presence,
  then finishes cleanup to `Destroyed`.
- L1: a committed `Stopping` record in a reopened `FileSessionStore` likewise resumes cleanup of
  its existing provider resource and ends `Destroyed`.
- L1: if a file-backed `Stopping` record outlives its provider resource (delete completed before
  terminal save), reopening treats that absence as cleanup proof and durably writes `Destroyed`.
- L1: a store that commits `Destroyed` then reports failure has already deleted the provider;
  restart leaves the durable terminal record unchanged and does not repeat cleanup.
- L1: that committed-then-error `Destroyed` path is also exercised through an actual reopened
  `FileSessionStore`; it remains terminal and does not repeat provider cleanup.
- L1: a declared workload is accepted only after its provider supplies an immutable guest
  workspace contract. Exact argv, descriptor/relay versions, relay identity, and `not_started`
  state are durable before `Provider::create`; an unsupported provider creates nothing.
- L1: `TartProvider.workloads` no longer exists. A recreated Tart provider receives exact declared
  argv from the durable launch passed by the daemon; it never uses the legacy `/bin/cat` fallback
  for that declared record and fences the configured guest workspace before any Tart command.
- L2 fake Tart: the fixed relay bootstrap sends the private descriptor after guest-agent readiness;
  exact acknowledgement advances durable launch status from `starting` to `ready`.
- L1/L2: restart retains a declared VM only after provider relay inspection proves exact
  session/attempt/relay-identity plus a `Ready`/`Attached` relay state. Exact inspection can promote
  durable `starting` to `ready`; missing or mismatched evidence triggers compensation, never launch.
- Not yet claimed: a published external v6 fixture checksum, operating-system fault injection,
  multi-writer crash/compensation evidence,
  physical relay inspection, full daemon restart reattachment, or relay-based single-workload
  attach/reconnect.

## Acceptance gate

- no provider-local map is required to determine declared workload or relay identity;
- every legacy record stays inspectable/stoppable and never becomes a declared workload;
- a declared workload survives daemon restart byte-for-byte;
- crash injection leaves one record, at most one VM, at most one guest workload, and a resumable or
  terminal cleanup plan;
- the v6 fixture is stable and documented before any physical or Attacca rollout.
