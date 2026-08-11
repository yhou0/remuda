# Work breakdown structure

Status: active backlog — current increment R2; DS-01/DS-02 have L1 implementation evidence

## Current execution checkpoint (2026-08-11)

| Task | Progress | Evidence / next boundary |
|---|---|---|
| BASE-01 | implemented | Guest-agent failure uses a 2s phase-specific command bound; three consecutive 224-test workspace runs pass while the dedicated 300ms list-timeout negative proves it does not wait for the fake command's 2s sleep. |
| BASE-02 | implemented (L1) | Frozen v1-v5 store fixtures have committed SHA-256 assertions and migrate to v6 as legacy semantics. |
| BASE-03 | started (L0) | `conformance/` freezes canonical v2 Hello and declared-workload StartSession requests, the typed Hello version/limits/capabilities/build-identity response, typed-operation-error responses, closed-schema negatives, and response correlation mismatch with SHA-256 pins. More control and attach fixtures remain open. |
| LD-01 | implemented | ADR 0003 accepts the fixed relay, 4-byte framing, and 65,536-byte payload cap. |
| LD-02 | implemented (L0) | `LaunchDescriptor` and `RelayDescriptor` validation/redaction tests pass in `remuda-core`. |
| LD-03 | implemented (L0) | Closed canonical JSON/base64 codec and exact 4-byte frame reader pass unit coverage. |
| LD-04 | implemented (L0) | Descriptor/bootstrap/workload Debug output is redacted; seeded-marker scans pass in `remuda-core`. |
| LD-05 | implemented (host/fake-Tart L2) | Fixed relay bootstrap receives one private descriptor and exact ack after Tart guest-agent readiness; declared attach calls only the fixed relay entrypoint, delivers its private proof, and waits for exact ack before bridging bytes. Guest relay, cleanup fault injection, and physical proof remain open. |
| GR-01 | implemented (L0) | ADR 0004 and exhaustive pure `GuestRelayPhase` transition tests define the one-child lifecycle. |
| GR-02 | implemented (L2) | Local Unix-socket fixture proves one child, identical bootstrap, conflict, inspection, private path modes, and terminal child-exit refusal without in-place relaunch. |
| GR-03 | implemented (L2 fixture + host admission) | Local relay verifies session/attempt plus bearer against the descriptor and supports sequential attach/detach/reconnect with one child PID; Tart declared attach uses fixed relay entrypoint and exact private-ack gating, without executing workload argv. Persistent endpoint composition remains GR-04/LD-05 work. |
| GR-04 | started (L1/L2 slice) | Exact relay inspection evidence gates restart retention of declared VMs; matching `Ready`/`Attached` evidence retains/promotes launch state, while absent/mismatched evidence compensates. Tart fake uses fixed `inspect` argv; physical inspection and reattachment remain open. |
| GR-05 | implemented (fixture L2) | Idempotent fixture stop removes child, socket, and private directory after absence evidence; an injected private-directory failure retains `Stopping` and succeeds only on retry. Tart VM delete retry and physical cleanup remain open. |
| IMG-02 | started (L0 source; physical capacity blocked) | `remuda-fixture` implements bounded framed PING/ECHO/WRITE/IDENTITY/SILENCE/EXIT behavior, workspace confinement, stable child nonce, and deterministic exit. Tart 2.34.0 Doctor passes, but 29 GiB free beside a 50 GiB cached base image blocks a safe clone/build; guest-image packaging and physical nonce/reconnect proof remain open. |
| DS-01 | implemented (L1 slice) | `sessions.v6` canonically hex-encodes exact declared argv and durable relay facts; v1-v5 fixture checksums are frozen while a published v6 fixture remains open. |
| DS-02 | implemented (L1 slice) | Declared workload admission persists exact argv, workspace, versions, relay identity, and `not_started` before provider create; Tart attach receives those durable facts after provider recreation, with no workload map. v1-v5 sources preserve legacy (`None`) semantics. Relay-ready and restart reconstruction remain GR-04/DS-05 work. |
| DS-03 | in progress (L1 slice) | v1-v5 decoders migrate to v6 without deriving argv from fingerprints; a declared released-v5 workload fingerprint fails closed, while the frozen, explicitly marked `sessions.v5t` shape migrates only its structured declared launch facts. Pre-rename recovery plus committed-v6 precedence and stale-temp removal pass; broader injected sync-failure fixtures remain open. |
| DS-04 | in progress (L1 slice) | File and memory stores reject duplicate session/attempt/idempotency identities and immutable-field rewrites; default compatibility-store exact lookups also fail closed on ambiguity, while the daemon routes session/attempt/idempotency lookup through the store boundary. Durable attempt/idempotency index and public bounded lookup remain open. |
| DS-05 | implemented (L1 slice) | Test-only failures before temporary-file creation, before rename, and after rename prove reopen either retains the old target or selects the committed v6 target; committed-but-error Provisioning/Booting/Stopping/Destroyed records reconcile safely without a second provider lifecycle. Real file-store Provisioning, declared-Booting, Stopping, provider-deleted-before-terminal-save, and committed-Destroyed boundaries reopen and reconcile without duplicate provider work. Operating-system fault and multi-writer matrices remain open. |
| CF-01 | started (L0) | Public language-neutral manifest pins canonical Hello and declared-workload StartSession fixtures plus exact successful Hello request/response frames, typed-error responses, closed-schema/correlation negatives on both directions, and empty/oversize response-frame bounds; independent Rust artifact tests validate hashes, framing, typed parsing, argv boundaries, structural error fields, and response correlation. The full corpus remains open. |
| CF-02 | started (L0/L1 lifecycle slices) | `remuda-conformance decode-only` validates manifest schema/version, path confinement, SHA-256 pins, exact request framing, typed request/response decoding, and mismatch semantics for the public corpus. `mock-daemon` runs capacity and immutable replay; `mock-daemon-process` additionally exercises Start/Stop response-loss, daemon-restart replay, binary attach half-close/reconnect, and wrong-token/wrong-attempt attach rejection with zero workload bytes, proving exact session/byte outcomes. Physical guest relay/Tart proof remains open. |
| CF-03 | started (L0/L1) | Hello responses have a public closed-schema typed parser and a SHA-256/frame-pinned identity fixture. The reference CLI rejects a success envelope without the current version, exact limits, supported operations, and valid build identity; the real daemon process also rejects the public incompatible-version Hello fixture with `protocol_incompatible` before any session allocation. Production build-digest publication and independent-client evidence remain open. |
| CF-04 | started (L0) | Public `expected/decisions.json` fixes seven typed consumer decision mappings, and `scenarios/*.json` gives each one a no-extra-provider decision fixture. The decode-only driver validates closed schemas, exact mapping, and checksums. Daemon-backed lifecycle corpus remains open. |

LD-01/LD-02 do not satisfy the R1 exit gate: no L2 delivery, replay, cleanup, or physical evidence
exists yet.

## Task conventions

Each task is small enough for one focused implementation change. A task includes its tests,
documentation delta, and receipt update; “implementation now, E2E later” is not a valid split.

| ID | Task | Depends on | Expected surfaces | Required test groups | Done when |
|---|---|---|---|---|---|
| BASE-01 | Stabilize fake-Tart phase timeouts | none | Tart test harness | BASE, PT negative | three full runs green |
| BASE-02 | Freeze legacy store fixtures | none | store fixtures | DS migration | checksums documented |
| BASE-03 | Freeze current v2 wire fixtures | none | wire fixtures | CF decode | canonical bytes recorded |
| LD-01 | Record launch-descriptor ADR | BASE-01 | ADR, guest contract | LD schema | decision accepted |
| LD-02 | Add descriptor domain types and bounds | LD-01 | core | LD-001..006 | invalid values rejected |
| LD-03 | Add closed descriptor encoding/framing | LD-02 | wire/provider-private module | LD-007..011 | canonical fixtures green |
| LD-04 | Add redacted descriptor diagnostics | LD-03 | errors/logging | LD-012..016 | seeded scan green |
| LD-05 | Deliver descriptor to fixed guest launcher | LD-03 | Tart provider | LD L2 | exact pre-readiness delivery |
| DS-01 | Design `sessions.v6` schema | LD-02, BASE-02 | store contract | DS-001..004 | schema reviewed |
| DS-02 | Persist normalized workload and relay facts | DS-01 | core/store | DS-005..009 | restart retains facts |
| DS-03 | Migrate v1-v5 records | DS-01 | file store | DS-010..016 | no workload invented |
| DS-04 | Add exact attempt/idempotency lookup index | DS-02 | daemon/store | CF-008..012 | bounded exact lookup |
| DS-05 | Cover every store crash point | DS-02 | daemon/store fixtures | DS-017..024 | deterministic convergence |
| GR-01 | Specify guest relay protocol/state machine | LD-01 | guest contract | GR schema | decision accepted |
| GR-02 | Implement guest relay fixture | LD-05 | guest fixture/image | GR-001..010 | one workload only |
| GR-03 | Implement attach/reconnect bridge | GR-02 | Tart provider | GR-011..018 | same process reattached |
| GR-04 | Implement relay inspection/reconciliation | DS-02, GR-02 | provider/daemon | GR-019..026 | restart converges |
| GR-05 | Implement stop and descriptor removal | GR-03 | provider/guest | GR-027..033 | terminal cleanup proven |
| IMG-01 | Publish reproducible image recipe | GR-02 | image assets/docs | PT preflight | digest and recipe recorded |
| IMG-02 | Build deterministic fixture workload | GR-02 | guest fixture | PT happy/negative | result and liveness deterministic |
| PT-01 | Extend doctor for relay/image/disk | IMG-01 | doctor/CLI | PT-001..006 | no-side-effect readback |
| PT-02 | Run physical happy path twice | IMG-02, GR-05 | physical harness | PT-007..014 | two current receipts |
| PT-03 | Run physical restart/reconnect matrix | PT-02 | physical harness | PT-015..022 | same workload observed |
| PT-04 | Run physical failure/cleanup matrix | PT-02 | physical harness | PT-023..034 | zero orphan/leak |
| CF-01 | Publish conformance fixture schema | BASE-03 | `conformance/` assets | CF-001..007 | independent parse works |
| CF-02 | Add process-level conformance driver | CF-01 | test tool | CF supported matrix | public UDS only |
| CF-03 | Add build/capability identity | CF-01 | Hello/Doctor | CF-013..018 | incompatible peer rejected |
| CF-04 | Publish typed decision mapping | CF-01 | docs/fixtures | CF-019..024 | no log parsing needed |
| AT-01 | Add Elixir v2 client | CF-02 | Symphony adapter | AT-001..010 | corpus passes |
| AT-02 | Add disabled `remuda_tart` route | AT-01 | Symphony config/registry | AT-011..016 | default does no work |
| AT-03 | Map ExecutionAttempt identity | AT-02, DS-04 | Symphony attempt store | AT-017..024 | replay/restart safe |
| AT-04 | Integrate tunnel/attach lifecycle | AT-03, GR-03 | Symphony launcher | AT-025..034 | reconnect and silence safe |
| AT-05 | Integrate credential/stop ordering | AT-04, GR-05 | broker/launcher | AT-035..044 | revoke/stop recovery safe |
| AT-06 | Add operator and dashboard readback | AT-03 | Symphony read model | AT-045..050 | next action visible |
| ROL-01 | Add no-side-effect shadow diagnostics | AT-02, CF-03 | deploy/health | ROL-001..005 | zero allocation |
| ROL-02 | Run zero-token physical canary | ROL-01, PT-04 | production entrypoint | ROL-006..010 | cleanup verified |
| ROL-03 | Run allowlisted real-ticket canary twice | ROL-02 | production entrypoint | ROL-011..018 | full delivery verified |
| ROL-04 | Rehearse new-dispatch rollback | ROL-03 | routing/deploy | ROL-019..024 | live attempts retain owner |
| OPS-01 | Package binaries and launchd service | PT-02 | release workflow | OPS-001..008 | clean install/start |
| OPS-02 | Add config/status/drain/logs | OPS-01 | CLI/daemon/docs | OPS-009..018 | no store reading needed |
| OPS-03 | Add orphan dry-run and cleanup | OPS-02 | CLI/daemon | OPS-019..026 | exact recoverable targets |
| OPS-04 | Test upgrade/rollback/uninstall | OPS-01, DS-03 | package harness | OPS-027..036 | state preserved/idempotent |
| OSS-01 | Publish integrator guide and case study | ROL-03 | public docs | doc link checks | claims have receipts |
| OSS-02 | Run independent evaluator | OPS-04, OSS-01 | public artifacts | UX-001..006 | no private help required |
| OSS-03 | Prepare v0.2 RC | all required | release/docs | full traceability | all required rows proven |

## Candidate change boundaries

Prefer these reviewable implementation changes:

1. descriptor ADR and red schema tests;
2. descriptor types/encoding;
3. store v6 plus migrations;
4. guest relay fixture and fake provider composition;
5. Tart relay integration and restart reconciliation;
6. image recipe and physical harness;
7. physical receipts only;
8. conformance assets and driver;
9. each Attacca adapter lifecycle slice separately;
10. packaging and operator commands separately from runtime semantics.

A candidate must not combine store migration with physical rollout or Attacca routing.
