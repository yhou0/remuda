# Master test strategy

Status: active quality contract

## Test objective

Prove externally observable guarantees under success, failure, interruption, race, migration, and
cleanup. Tests are organized by evidence layer and stable case ID so implementation changes, review,
receipts, and the guarantee ledger share one vocabulary.

## Evidence layers

| Layer | Boundary | Purpose | Cannot prove |
|---|---|---|---|
| L0 | pure types/state/codec/path functions | exhaustive bounds, transitions, deterministic decisions | daemon composition or OS behavior |
| L1 | real daemon/client UDS subprocess | public protocol, store, admission, attach, restart, cleanup | Tart/guest behavior |
| L2 | fake Tart executable plus real guest-relay fixture | argv, descriptor, relay, process and compensation composition | real macOS VM/image behavior |
| L3 | physical supported Mac/Tart/image | actual VM, guest agent, mount, relay, restart and cleanup | Attacca policy/consumer behavior |
| L4 | real Attacca production entrypoint | cross-layer identity, retry, tunnel, credentials, result and rollout | unsupported profiles/providers |

Every case declares its minimum layer. Higher-layer success does not remove lower deterministic tests;
lower-layer success does not close a higher-layer guarantee.

## Test dimensions

Each applicable feature includes:

- positive happy path;
- malformed/unknown/one-over-bound input;
- wrong identity/authority;
- response loss and retry;
- process/daemon restart at every durable edge;
- concurrent duplicate/conflicting request;
- early exit, silence, half-close, and disconnect;
- provider/guest external loss;
- save/cleanup failure and repeated cleanup;
- legacy migration and rollback compatibility;
- path/permission/symlink confinement;
- resource capacity/disk/output/frame/time bounds;
- seeded-secret negative scan;
- operator readback and next action;
- no-work/default path and no hidden fallback;
- controlled mutation proving the guard test fails.

## Determinism rules

- prefer observable conditions over sleeps;
- phase timeouts are separate and report the timed-out phase;
- fake executables record exact argv boundaries and process IDs;
- fixture workload exposes a stable child nonce for reconnect proof;
- random identities are generated per test and never asserted by reconstruction;
- tests own isolated temporary state/socket/workspace/image names;
- concurrency tests use barriers/hooks, not scheduler luck;
- secret markers are unique high-entropy test values and never real credentials;
- physical tests resolve exact resources before injection/cleanup.

## Public-boundary acceptance

Behavioral tests enter through:

- `remuda` or a conformance client over the real UDS;
- the actual `remudad` subprocess and configured provider boundary;
- the production Attacca launcher/admission/stop entrypoints at L4.

Direct calls to private methods may prove pure behavior but do not close a public guarantee. A mock
that bypasses framing, store, process lifecycle, or adapter selection is not acceptance evidence.

## Fault injection architecture

Named hooks/fixtures should exist at:

- store insert/save/rename/fsync;
- provider clone/run/list/stop/delete;
- descriptor write/read/ack;
- relay start/inspect/attach/stream/stop;
- public response write after side effect;
- attach disconnect and output pressure;
- exact lookup/pagination;
- Attacca tunnel, broker mint/revoke, attempt save, launcher port, result delivery;
- installer replace/service restart/config migration.

Hooks are test-only composition seams, not production behavior flags. Physical injections use real
process/VM operations only inside the exact canary scope.

## Race coverage

Required races:

- two identical/conflicting StartSession requests at capacity one;
- start response loss concurrent with caller retry;
- daemon restart between provider effect and store save;
- attach vs stop; two attaches; disconnect vs output;
- relay bootstrap replay vs original start;
- janitor/orphan cleanup vs active lease/late writer;
- Attacca retry timer vs recovery owner;
- operator stop/reset vs natural completion;
- rollout disable vs already accepted attempt;
- upgrade/restart vs live session.

Each race asserts final authorities, resource counts, exact attempt/workload count, and safe next
action—not merely absence of panic.

## Secret and privacy testing

Scan exact seeded marker across:

- host/guest process argv and ordinary environment;
- daemon, provider, relay, launchd, Attacca, and test logs;
- durable stores, fixtures, status/inspect/Doctor responses;
- host workspace and image filesystem;
- crash dumps where enabled;
- private guest target during delivery (the sole allowed location);
- all surfaces again after stop/uninstall.

Debug/Display serialization for secret-bearing types is separately tested. Evidence truncation must
not reveal prefixes/suffixes of the marker.

## Performance and resource budgets

Budgets are correctness guards, not optimization targets:

- control/attach/descriptor/relay frame maxima;
- output retention and diagnostic bounds;
- startup/descriptor/relay attach/stop phase deadlines;
- maximum sessions and child count;
- disk admission headroom;
- store/session pagination bounds;
- process/FD/socket/thread count before and after tests;
- physical startup/reattach/cleanup timing recorded per receipt.

Changes to budgets require evidence, compatibility review, and one-over-limit tests.

## Flake and quarantine policy

- required tests are never silently ignored or retried to green in CI;
- a flaky required test makes the candidate not green;
- quarantine is allowed only with owner, issue, exact missing guarantee, and release-gate impact;
- physical rerun resets consecutive-success streak unless the failure was proven harness-only and
  recorded;
- broad timeout inflation without phase evidence is rejected.

## Validation suites

| Suite | Required before focused commit | Before physical receipt | Before Attacca canary | Before release |
|---|---|---|---|---|
| formatting/lints/diff check | yes | yes | yes | yes |
| affected L0/L1 | yes | yes | yes | yes |
| full workspace | when runtime/store/wire changes | yes | yes | yes |
| fake Tart/relay L2 | affected cases | full | full | full |
| physical L3 | no | selected/full gate | full supported profile | current full |
| conformance corpus | affected fixtures | yes | full independent client | full |
| Attacca L4 | no | no | full selected profile | current full |
| install/upgrade/rollback | package changes | candidate install | selected host | full matrix |
| secret/mutation guards | affected cases | full physical marker | joint marker/decision guards | full |

## Receipt rules

Receipts include candidate/toolchain/environment identity, exact case IDs, commands, expected/actual
results, timings/bounds, resource baseline/final, redaction, failures/skips, and artifact links. A
green CI badge alone is not a receipt for L3/L4.
