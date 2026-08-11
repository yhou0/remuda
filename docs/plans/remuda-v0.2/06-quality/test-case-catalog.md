# Test case catalog

Status: planned executable inventory

The minimum layer is mandatory. `Guard` marks a load-bearing case that also needs a controlled
negative/mutation demonstration.

## Baseline and harness

| ID | Layer | Scenario | Expected result | Guard |
|---|---|---|---|---|
| BASE-001 | L1 | full workspace run under normal load | all discovered tests pass | no |
| BASE-002 | L2 | fake-Tart mismatch case under controlled CPU/process load | phase-specific readiness failure, not clone timeout | yes |
| BASE-003 | L1 | invalid daemon option/bind failure | bounded non-zero exit; child reaped | no |
| BASE-004 | L1 | test harness forced daemon exit | exit observed; no leaked child/socket | yes |
| BASE-005 | L0 | frozen store/wire fixture checksums | exact expected checksums | no |

## Private launch descriptor

| ID | Layer | Scenario | Expected result | Guard |
|---|---|---|---|---|
| LD-001 | L0 | canonical descriptor round-trip | exact structured equality | no |
| LD-002 | L0 | unknown field at every object level | closed-schema rejection | yes |
| LD-003 | L0 | zero, max, and max+1 descriptor frame | valid bounds; typed oversize | yes |
| LD-004 | L0 | empty/oversized/control-byte argv | rejected before provider work | yes |
| LD-005 | L0 | invalid session/attempt/image/workspace/expiry | typed validation rejection | no |
| LD-006 | L0 | maximum JSON nesting/string/bootstrap sizes | bounded success/rejection | no |
| LD-007 | L2 | descriptor split across every byte boundary | exact incremental decode | no |
| LD-008 | L2 | truncated length/payload and trailing control bytes | no child; typed failure | yes |
| LD-009 | L2 | descriptor followed by application bytes | descriptor consumed once; first app byte preserved | yes |
| LD-010 | L2 | shell metacharacters/spaces in argv elements | exact argv boundaries; no shell | yes |
| LD-011 | L2 | relay ack wrong/missing/oversized/not UTF-8 | zero workload bytes; compensation | yes |
| LD-012 | L0/L2 | Debug/Display/log/status serialization | no bootstrap/descriptor marker | yes |
| LD-013 | L2 | expired descriptor/bootstrap | no child/private residue | no |
| LD-014 | L2 | identical descriptor replay | existing relay; one child | yes |
| LD-015 | L2 | conflicting descriptor replay | typed conflict; original preserved | yes |
| LD-016 | L2 | partial file/directory permission failure | cleanup or retained typed plan; no unsafe mode | yes |

## Durable workload state

| ID | Layer | Scenario | Expected result | Guard |
|---|---|---|---|---|
| DS-001 | L0 | v6 encode/decode minimum/maximum record | stable canonical record | no |
| DS-002 | L0 | v6 malformed/unknown/oversized workload fields | startup/store rejection | yes |
| DS-003 | L0 | fingerprint includes workload/descriptor/relay version | conflicts detected | yes |
| DS-004 | L0 | secret-bearing fields absent from durable type | compile/schema guard | yes |
| DS-005 | L1 | accepted declared workload persisted | exact argv and launch facts inspectable internally | no |
| DS-006 | L1 | identical replay before/after restart | same session; one provider effect | yes |
| DS-007 | L1 | changed argv/image/workspace/version with same key | author conflict; no effect | yes |
| DS-008 | L1 | exact lookup by attempt/idempotency/session | zero or one correct record | no |
| DS-009 | L1 | duplicate unique identity corruption fixture | integrity error, never arbitrary selection | yes |
| DS-010 | L1 | migrate v1 record | legacy semantics, inspect/stop, no declared workload | no |
| DS-011 | L1 | migrate v2 record | same | no |
| DS-012 | L1 | migrate v3 record | same | no |
| DS-013 | L1 | migrate v4 record | same | no |
| DS-014 | L1 | migrate released v5 record | same | no |
| DS-015 | L1 | migrate transitional workload fingerprint fixture | explicit rule; never parse argv from text | yes |
| DS-016 | L1 | migration interrupted before/after rename/fsync | source recoverable; one valid target | yes |
| DS-017 | L1/L2 | crash after Accepted save | no provider effect or safe resume | no |
| DS-018 | L1/L2 | crash after provider create before identity save | fenced reconcile/compensate; no duplicate | yes |
| DS-019 | L1/L2 | crash after relay starting save | inspect existing relay before action | yes |
| DS-020 | L1/L2 | crash after relay ready before response | replay returns original session/workload | yes |
| DS-021 | L1/L2 | crash after Stopping before relay stop | cleanup resumes; capacity retained | no |
| DS-022 | L1/L2 | crash after relay stop before VM delete | no workload relaunch; delete resumes | no |
| DS-023 | L1/L2 | crash after VM delete before terminal save | absence becomes terminal evidence | no |
| DS-024 | L2 | remove provider workload memory and restart | declared workload never becomes `/bin/cat` | yes |

## Guest relay

| ID | Layer | Scenario | Expected result | Guard |
|---|---|---|---|---|
| GR-001 | L0 | every allowed relay transition | accepted exactly as table | no |
| GR-002 | L0 | every illegal relay transition | typed rejection | yes |
| GR-003 | L2 | first valid bootstrap | one child/endpoint/nonce | no |
| GR-004 | L2 | identical concurrent bootstrap | one child; both observe same relay | yes |
| GR-005 | L2 | conflicting concurrent bootstrap | one winner; conflict; no second child | yes |
| GR-006 | L2 | pre-existing symlink/wrong owner/mode session root | fail closed; no escape | yes |
| GR-007 | L2 | child early exit before ready | typed terminal; bounded stderr | no |
| GR-008 | L2 | relay crash during child start | reconcile/cleanup; at most one child | yes |
| GR-009 | L2 | inspect does not start child | observation only | yes |
| GR-010 | L2 | relay state output bounds | typed truncation, no unbounded memory | no |
| GR-011 | L1/L2 | attach exact identity/capability | ack consumed; opaque bytes begin | no |
| GR-012 | L1/L2 | wrong identity/capability | zero workload bytes | yes |
| GR-013 | L1/L2 | two concurrent attaches | one attached; second typed busy | yes |
| GR-014 | L1/L2 | binary echo including NUL/invalid UTF-8 | byte-identical | no |
| GR-015 | L1/L2 | caller half-close | declared direction closes; other remains valid | no |
| GR-016 | L1/L2 | clean disconnect/reconnect | same child nonce | yes |
| GR-017 | L1/L2 | disconnect during healthy silence | session/workload retained | yes |
| GR-018 | L1/L2 | disconnect during output pressure | bounded declared retention/data-loss evidence | yes |
| GR-019 | L1/L2 | daemon restart while relay Ready | inspect and attach same nonce | yes |
| GR-020 | L1/L2 | daemon restart while attached | same workload or typed declared transport loss; no relaunch | yes |
| GR-021 | L2 | VM alive, relay absent | workload-loss failure; VM cleanup | no |
| GR-022 | L2 | relay alive, durable identity mismatch | integrity/security failure; no attach | yes |
| GR-023 | L2 | external VM deletion | terminal provider loss; no replacement | no |
| GR-024 | L2 | provider list/relay inspect unavailable | uncertainty blocks new start | yes |
| GR-025 | L2 | late stale observation after stop begins | cannot return session to Running | yes |
| GR-026 | L2 | restart with terminal record and unexpected relay | orphan conflict, exact fenced cleanup | yes |
| GR-027 | L2 | normal stop | child/endpoint/private files removed | no |
| GR-028 | L2 | repeated stop | same terminal result | no |
| GR-029 | L2 | child ignores graceful stop | bounded kill escalation and evidence | no |
| GR-030 | L2 | relay stop fails once | Stopping/capacity retained; retry succeeds | yes |
| GR-031 | L2 | Tart delete fails once | Stopping retained; retry succeeds | yes |
| GR-032 | L2 | stop races attach/reconnect | no bytes after terminal ack; cleanup wins | yes |
| GR-033 | L2/L3 | seeded marker scan during/after stop | allowed only private target during delivery; zero after | yes |

## Physical Tart

| ID | Layer | Scenario | Expected result | Guard |
|---|---|---|---|---|
| PT-001 | L3 | supported host/image/relay Doctor | exact green compatibility | no |
| PT-002 | L3 | unsupported Tart/macOS/architecture | reject before clone | yes |
| PT-003 | L3 | wrong image/relay capability | reject before workload | yes |
| PT-004 | L3 | disk below threshold | reject before clone | yes |
| PT-005 | L3 | unsafe socket/state/private root mode | refuse startup/admission | yes |
| PT-006 | L3 | capacity one already used | capacity-busy; no second clone | yes |
| PT-007 | L3 | digest-pinned clone/boot/descriptor/ready | exact phase evidence | no |
| PT-008 | L3 | fixture identity/nonce | exact session/attempt and stable nonce | no |
| PT-009 | L3 | binary stream | byte-identical | no |
| PT-010 | L3 | guest workspace write/public API read | matching SHA-256 | no |
| PT-011 | L3 | disconnect/reconnect | same nonce | yes |
| PT-012 | L3 | daemon restart/reconnect | same nonce | yes |
| PT-013 | L3 | StopSession/workspace preservation | zero resource; result remains | yes |
| PT-014 | L3 | second full run capacity reuse | succeeds; new nonce/attempt | no |
| PT-015 | L3 | kill daemon at relay-starting edge | recover/compensate; no second child | yes |
| PT-016 | L3 | kill daemon after relay ready before response | replay/lookup original | yes |
| PT-017 | L3 | kill daemon during attach | same child or typed transport loss; no relaunch | yes |
| PT-018 | L3 | kill daemon during Stopping | cleanup resumes | yes |
| PT-019 | L3 | long healthy silence | remains attachable | no |
| PT-020 | L3 | external Tart stop/delete | terminal loss; no replacement | no |
| PT-021 | L3 | wrong readiness identity | zero workload bytes; cleanup | yes |
| PT-022 | L3 | conflicting duplicate bootstrap | no second child | yes |
| PT-023 | L3 | relay stop failure injection | capacity retained; retry | yes |
| PT-024 | L3 | Tart stop failure injection | same | yes |
| PT-025 | L3 | Tart delete failure injection | same | yes |
| PT-026 | L3 | workspace symlink/traversal read | typed rejection | yes |
| PT-027 | L3 | descriptor/bootstrap marker scan | zero forbidden occurrences | yes |
| PT-028 | L3 | host process/FD/socket baseline vs final | no leak | no |
| PT-029 | L3 | VM/private guest directory baseline vs final | no leak | no |
| PT-030 | L3 | full canary repeated consecutively | two green receipts | no |
| PT-031 | L3 | guest mount/readback differs from configured workspace | typed mismatch before application work | yes |
| PT-032 | L3 | failure after descriptor delivery before ready | descriptor/private target removed; no child/VM residue | yes |
| PT-033 | L3 | new start while prior cleanup is incomplete | capacity-busy; no second clone | yes |
| PT-034 | L3 | reusable image scan after canary | no session/bootstrap marker baked or retained | yes |

## Conformance and protocol

| ID | Layer | Scenario | Expected result | Guard |
|---|---|---|---|---|
| CF-001 | L0 | canonical Hello/control fixtures | exact decode/encode | no |
| CF-002 | L0/L1 | unsupported major/minor requirement | typed rejection before side effect; process runner proves no durable session allocation | yes |
| CF-003 | L0/L1 | missing required capability | reject before admission | yes |
| CF-004 | L0 | unknown fields and nesting/frame limits | bounded typed rejection | yes |
| CF-005 | L1 | response request-ID mismatch/trailing frame | client rejects | yes |
| CF-006 | L1 | attach binary/half-close plus wrong token/attempt identity | exact semantics; typed rejection before workload bytes | no |
| CF-007 | L1 | typed errors compared structurally | no log-text dependency | yes |
| CF-008 | L1 | identical response-loss replay | original session | yes |
| CF-009 | L1 | exact lookup zero result | explicit absence | no |
| CF-010 | L1 | exact lookup one result | exact record | no |
| CF-011 | L1 | exact lookup multiple/corrupt result | integrity error | yes |
| CF-012 | L1 | bounded pagination/cursor invalidation | no false absence/oversize | yes |
| CF-013 | L1 | build digest/capability match | client proceeds | no |
| CF-014 | L1 | build allowlist mismatch | client blocks before start | yes |
| CF-015 | L1 | old client/new daemon | declared compatibility behavior | no |
| CF-016 | L1 | new client/old daemon | missing capability typed | no |
| CF-017 | L2 | provider/image cannot execute advertised capability | controlled misadvertisement detected | yes |
| CF-018 | L1 | independent client full supported corpus | all scenarios green | no |
| CF-019 | L1 | capacity decision mapping | wait/requeue, no fallback | yes |
| CF-020 | L1 | uncertainty decision mapping | reconcile before start | yes |
| CF-021 | L1 | terminal workload mapping | new attempt required | no |
| CF-022 | L1 | Stopping mapping | repeat cleanup/capacity occupied | no |
| CF-023 | L1 | provider loss mapping | no transparent replacement | yes |
| CF-024 | L1 | mutate consumer decision mapping | corpus fails intended case | yes |

## Attacca adapter and rollout

| ID | Layer | Scenario | Expected result | Guard |
|---|---|---|---|---|
| AT-001 | L4 fixture | Elixir canonical decode/encode | conformance equality | no |
| AT-002 | L4 fixture | truncated/oversized/mismatched response | typed client error | yes |
| AT-003 | L4 fixture | attach binary/ack separation | AppServer sees first app byte | yes |
| AT-004 | L4 fixture | token/descriptor logging | markers absent | yes |
| AT-005 | L4 fixture | Hello build/capability mismatch | block before workspace/session | yes |
| AT-006 | L4 fixture | client timeout before side effect | bounded retry decision | no |
| AT-007 | L4 fixture | client timeout after uncertain side effect | reconcile decision | yes |
| AT-008 | L4 fixture | exact error decision mapping | expected Attacca action | no |
| AT-009 | L4 fixture | malformed unknown error kind | generic safe failure, no atom leak | yes |
| AT-010 | L4 fixture | corpus checksum mismatch | refuse incompatible suite/build | no |
| AT-011 | L4 | adapter globally disabled | no tunnel/workspace/token/session | yes |
| AT-012 | L4 | host runtime kind not Remuda | existing path unchanged | yes |
| AT-013 | L4 | unselectable/stale-health host | fail before allocation | no |
| AT-014 | L4 | no dispatchable tracker work | zero Remuda/broker cost | yes |
| AT-015 | L4 | profile/image/capability mismatch | typed preflight failure | no |
| AT-016 | L4 | shadow diagnostics | Hello/Doctor only; zero side effect | yes |
| AT-017 | L4 | deterministic identity mapping | stable key for exact immutable input | no |
| AT-018 | L4 | changed host/image/workspace/workload | new attempt/key required | yes |
| AT-019 | L4 | Start response lost before session ID save | identical replay finds original | yes |
| AT-020 | L4 | Attacca restart before/after each attempt phase | one session/workload; safe next action | yes |
| AT-021 | L4 | retry timer races recovery owner | recovery serialized; no new start | yes |
| AT-022 | L4 | capacity busy | bounded wait/requeue; no fallback | yes |
| AT-023 | L4 | selected host unavailable before effects | caller policy may choose new attempt | no |
| AT-024 | L4 | selected host unavailable after effects | original preserved; explicit new attempt | yes |
| AT-025 | L4 | launcher start happy path | attached Port only after proof | no |
| AT-026 | L4 | attach wrong identity/ack failure | no AppServer bytes; cleanup | yes |
| AT-027 | L4 | Port disconnect/reconnect | same workload/session | yes |
| AT-028 | L4 | long silent command | no transport-invented stall | yes |
| AT-029 | L4 | two attach consumers | one owner; typed busy | no |
| AT-030 | L4 | daemon restart with live AppServer | adapter reattaches/reports exact loss | yes |
| AT-031 | L4 | relay/VM loss | typed terminal; no replacement | no |
| AT-032 | L4 | cancellation races disconnect | one stop owner | yes |
| AT-033 | L4 | tracker deactivates before admission | no VM/token | yes |
| AT-034 | L4 | tracker deactivates after acceptance | cleanup original; no fallback | yes |
| AT-035 | L4 | broker issue failure before Start | no session/VM | no |
| AT-036 | L4 | bootstrap rejected/expired | revoke/cleanup; typed result | yes |
| AT-037 | L4 | workspace result before revoke/stop | correct ordering | no |
| AT-038 | L4 | broker/AuthBridge revoke fails | attempt preserved; no duplicate | yes |
| AT-039 | L4 | Stop response lost | repeated stop/inspect terminal | yes |
| AT-040 | L4 | Stop cleanup incomplete | retry same cleanup; capacity retained | no |
| AT-041 | L4 | operator stop/reset | exact Remuda attempt only | yes |
| AT-042 | L4 | workspace cleanup while lease live | refused | yes |
| AT-043 | L4 | workspace cleanup after terminal | permitted under outer authority | no |
| AT-044 | L4 | result delivery failure after Remuda terminal | delivery retries without VM relaunch | yes |
| AT-045 | L4 | dashboard active readback | host/session/phase/next action visible | no |
| AT-046 | L4 | dashboard uncertainty/readback failure | authority unavailable, not stale success | yes |
| AT-047 | L4 | persistent logs across deploy restart | prior lifecycle evidence retained/redacted | no |
| AT-048 | L4 | runtime-route disable while attempt live | live attempt retains Remuda owner | yes |
| AT-049 | L4 | controlled hidden local fallback mutation | test fails | yes |
| AT-050 | L4 | controlled duplicate retry-owner mutation | test fails | yes |

## Rollout gates

| ID | Layer | Scenario | Expected result | Guard |
|---|---|---|---|---|
| ROL-001 | L4 deploy | installed Remuda not present in registry | zero Attacca reachability/allocation | no |
| ROL-002 | L4 deploy | disabled registry route | health may be explicit-only; dispatch zero cost | yes |
| ROL-003 | L4 deploy | shadow Hello/Doctor success | typed evidence delivered; zero session/token/workspace | no |
| ROL-004 | L4 deploy | shadow build/image/capability mismatch | fail closed; zero side effect | yes |
| ROL-005 | L4 deploy | shadow tunnel cleanup failure | typed deploy failure; no dispatch enablement | yes |
| ROL-006 | L4 physical | zero-token fixture start/attach | exact workload and result | no |
| ROL-007 | L4 physical | zero-token Attacca restart | one Remuda session/workload | yes |
| ROL-008 | L4 physical | zero-token disconnect/reconnect | same fixture nonce | yes |
| ROL-009 | L4 physical | zero-token stop/cleanup | zero resource; capacity reusable | no |
| ROL-010 | L4 physical | zero-token dashboard/receipt delivery | all required consumers receive evidence | no |
| ROL-011 | L4 physical | allowlisted real ticket happy path | Codex result delivered; terminal cleanup | no |
| ROL-012 | L4 physical | real ticket Attacca restart | one attempt; recovered stream/state | yes |
| ROL-013 | L4 physical | real ticket long silence | no transport timeout misclassification | yes |
| ROL-014 | L4 physical | real ticket credential revoke failure | preserved attempt; bounded retry | yes |
| ROL-015 | L4 physical | real ticket Stop response loss | repeated stop converges | yes |
| ROL-016 | L4 physical | second real ticket canary | second consecutive success | no |
| ROL-017 | L4 physical | capacity one occupied | wait/requeue; no fallback | yes |
| ROL-018 | L4 physical | selected host disappears after side effect | no runnerd/local transfer | yes |
| ROL-019 | L4 deploy | disable route before a new dispatch | new work uses declared prior route | no |
| ROL-020 | L4 deploy | disable route while Remuda attempt live | live attempt remains Remuda-owned | yes |
| ROL-021 | L4 deploy | rollback binaries with compatible state | same attempt remains recoverable | no |
| ROL-022 | L4 deploy | rollback binary cannot read store/capability | explicit refusal; current candidate recoverable | yes |
| ROL-023 | L4 deploy | retirement inventory contains active/durable runnerd row | removal blocked | yes |
| ROL-024 | L4 deploy | retirement inventory empty for profile | targeted old path removable with receipt | no |

## Operator, release, and evaluation

| ID | Layer | Scenario | Expected result | Guard |
|---|---|---|---|---|
| OPS-001 | package | archive/checksum/signature/provenance | exact verified artifacts | no |
| OPS-002 | package | archive contains forbidden path/secret/state | build fails | yes |
| OPS-003 | host | install clean supported Mac | service Hello/Doctor green | no |
| OPS-004 | host | unsafe install/config/state/socket ownership/mode | refuse with repair action | yes |
| OPS-005 | host | repeated install | idempotent active version | no |
| OPS-006 | host | interrupted artifact replacement | old or new valid version; no partial active link | yes |
| OPS-007 | host | launchd process exists but UDS/Hello fails | install/start fails typed | yes |
| OPS-008 | host | artifact/build mismatch after start | verification fails before routing | yes |
| OPS-009 | L1 | config valid/unknown/malformed/bounds | exact validation | no |
| OPS-010 | L1 | config precedence | documented effective values | yes |
| OPS-011 | L1 | redacted effective config | no secret/private marker | yes |
| OPS-012 | L1/L3 | status empty/active/stopping/terminal | accurate bounded readback | no |
| OPS-013 | L1/L3 | drain with live session | new admission blocked; live attach/stop works | yes |
| OPS-014 | L1 | logs guidance/path | exact existing redacted surface | no |
| OPS-015 | L1/L3 | orphan dry-run | exact proposed targets, no mutation | yes |
| OPS-016 | L1/L3 | orphan cleanup active lease | refused | yes |
| OPS-017 | L1/L3 | orphan cleanup exact stale resource | cleaned and verified | no |
| OPS-018 | L1 | cleanup path/ID injection attempt | confined/rejected | yes |
| OPS-019 | host | upgrade empty/terminal state | current version healthy | no |
| OPS-020 | host/L3 | upgrade live relay session | same workload or explicit supported drain policy | yes |
| OPS-021 | host | upgrade store migration interrupted | recoverable backup/source | yes |
| OPS-022 | host | rollback compatible store | previous healthy | no |
| OPS-023 | host | rollback incompatible v6 store | explicit refusal, current service recoverable | yes |
| OPS-024 | host | repeated rollback | idempotent | no |
| OPS-025 | host | uninstall with live session | explicit drain/stop refusal or policy; no silent kill | yes |
| OPS-026 | host | uninstall after terminal | service/binaries removed; workspace/state policy explained | no |
| OPS-027 | host | repeated uninstall/partial install | idempotent, confined | yes |
| OPS-028 | host | final marker/process/socket/VM scan | zero forbidden residue | yes |
| OPS-029 | host | config schema upgrade with deprecated field | explicit migration/warning; no silent reinterpretation | no |
| OPS-030 | host/L3 | service restart with live relay session | same workload/nonce after reconciliation | yes |
| OPS-031 | host | log rotation/retention during active session | bounded logs; lifecycle evidence retained | no |
| OPS-032 | host | store backup permissions/content scan | owner-only; no raw secret | yes |
| OPS-033 | host | uninstall preserving state by default | exact preserved path reported | no |
| OPS-034 | host | explicit state removal after empty verified inventory | only exact Remuda state removed | yes |
| OPS-035 | host | crash between old/new service activation | one active binary/service; recovery documented | yes |
| OPS-036 | host/L3 | rollback requested with live incompatible session | refused or drained by declared policy; no daemon transfer | yes |
| UX-001 | external | public README boundary comprehension | correct supported/non-goal summary | no |
| UX-002 | external | pristine Mock demo | <=10 min; zero residue | no |
| UX-003 | external | injected failure diagnosis | typed next action without source | no |
| UX-004 | external/L3 | physical quickstart after cached image | <=30 min; correct result/cleanup | no |
| UX-005 | external | status/drain/uninstall | succeeds from docs | no |
| UX-006 | external | undocumented maintainer intervention | step fails and creates tracked doc/UX task | yes |
