# Operator preview plan

Status: planned

## Operator guarantee

An operator can install, configure, start, inspect, drain, recover, upgrade, roll back, and uninstall
Remuda on a supported Mac without reading source or editing the durable store. Every destructive
operation names exact Remuda-owned targets and supports a dry run where practical.

## Distribution artifacts

Per release/tag:

- architecture-specific `remuda` and `remudad` archive;
- SHA-256 checksums and provenance/build metadata;
- signature/notarization evidence where available;
- launchd plist template or installer-owned service definition;
- default config example and JSON schema;
- compatibility manifest listing protocol/capabilities, store range, macOS/Tart range, and guest
  image/relay contract;
- SBOM, dependency/license report, changelog, and rollback notes.

Artifacts must not contain local state, sockets, credentials, private image references, or developer
paths.

## Filesystem and service layout

One documented layout owns:

- installed binaries and active-version link;
- owner-only configuration;
- owner-only durable state;
- owner-only UDS;
- structured logs and retention;
- release cache for one rollback version;
- no guest/bootstrap secret cache.

Exact macOS paths are chosen before OPS-01 and remain configurable only where operationally useful.
The service runs as an explicit user, sets safe umask, creates parent directories deterministically,
and refuses unsafe ownership/modes.

## Configuration

One versioned config file covers provider, socket/state, capacity, capabilities, Tart executable and
timeouts, image policy, guest workspace/relay compatibility, disk admission, logging, and cleanup.

Commands:

- `remudad check-config --config PATH`;
- `remudad print-effective-config --redacted`;
- `remuda doctor` for live non-secret checks;
- `remuda status --output human|json` for daemon/build/provider/capacity/session health.

Precedence is explicit: command flags for one-shot diagnostics, then config, then documented defaults.
Ambient environment is not a hidden general configuration surface.

## Lifecycle commands

| Operation | Required behavior |
|---|---|
| install | verify checksum/signature, place versioned artifacts, validate config, load service |
| start/restart | wait for UDS and Hello/build readiness; never infer from process existence alone |
| status | report build, protocol/capabilities, provider/image/disk, capacity, sessions, cleanup health |
| drain | reject new admission while existing sessions remain inspectable/attachable/stoppable |
| logs | give exact structured log path/query guidance with redaction |
| orphan inspect | compare durable/provider/relay reality and show exact proposed actions |
| orphan cleanup | require exact fence, dry-run output, active-lease protection, and post-check |
| upgrade | preflight store compatibility, drain policy, replace atomically, verify, preserve rollback |
| rollback | refuse if target cannot read current store/capabilities; preserve live ownership |
| uninstall | drain/stop policy, unload service, remove only owned artifacts, explain preserved state |

## Upgrade and rollback matrix

Test:

- previous preview -> current with empty state;
- previous preview -> current with terminal records;
- previous preview -> current with live Mock session;
- previous preview -> current with live physical relay session at an authorized gate;
- current -> previous rollback before store migration;
- current -> previous after migration when backward readability is supported;
- explicit refusal when rollback cannot read v6;
- interrupted binary replacement, service restart, and config migration;
- repeated install/uninstall and partial prior installation.

No installer rewrites a live store without backup/validation and explicit compatibility.

## Observability schema

Human and JSON status expose:

- daemon version/build/process generation;
- protocol and capability set;
- config source and redacted effective identity;
- provider/Tart/image/relay compatibility;
- disk headroom and capacity used/available/draining;
- each session's non-secret IDs, phase, age, provider/relay observation, cleanup intent, and next
  action;
- state/log/socket paths where safe;
- last reconciliation/janitor result and bounded failure evidence.

## Required tests

OPS-001 through OPS-036 cover archive integrity, unsafe permissions, config precedence/unknown fields,
service readiness, drain, status/log redaction, orphan dry-run/fencing, installation idempotency,
upgrade/store migration, rollback refusal/recovery, uninstall preservation, and interrupted actions.

## Acceptance gate

- clean supported Mac installs from public artifact to green Doctor/status;
- restart/upgrade/rollback never creates a duplicate workload;
- active session and workspace protection survive every operator command;
- uninstall is idempotent and explains preserved state/workspaces/images;
- troubleshooting reaches a typed next action without manual store edits or Tart command knowledge.
