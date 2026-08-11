# Open-source adoption plan

Status: proposed product plan

Date: 2026-08-11

Detailed execution: [operator preview](plans/remuda-v0.2/05-operations-adoption/operator-preview.md),
[adoption execution](plans/remuda-v0.2/05-operations-adoption/adoption-execution.md), and the
[master test strategy](plans/remuda-v0.2/06-quality/master-test-strategy.md).

## Positioning

Remuda should be presented as the reliable host-local runtime for one long-lived macOS VM workload,
not as a fleet scheduler or another VM CLI.

The concise promise is:

> Start one digest-pinned Tart workload, reconnect to it after client or daemon interruption, keep
> one authoritative workspace, and reclaim the VM without teaching every orchestrator Tart failure
> handling.

Attacca is the demanding reference consumer and case study. It should validate the abstraction,
not dominate the public vocabulary or force tracker-specific concepts into the protocol.

## Target users and first successful outcomes

| Audience | First outcome | Required public path |
|---|---|---|
| Evaluator without Apple hardware | understand the lifecycle and run it end to end | ten-minute Mock demo |
| Mac developer | run one fixture in Tart and retrieve a result | signed binary, pinned image, guided quickstart |
| Orchestrator integrator | implement start/replay/attach/stop safely | protocol guide, fixtures, conformance driver |
| Operator | install, upgrade, diagnose, drain, and uninstall | launchd package, doctor/status, runbook |
| Contributor | fix a lifecycle case without a large VM image | deterministic fake Tart and Mock fault fixtures |

## Adoption blockers to remove in order

### 1. A physically valid product core

Do not spend the project's credibility on launch announcements before the declared workload can
learn its identity, survive daemon restart through a guest relay, write a result, and clean up twice
on a real Mac. The Phase 0 gates in the Attacca plan are the first adoption work.

### 2. Installation that does not require repository knowledge

Ship universal or architecture-specific macOS release archives with checksums, provenance, and an
owner-only launchd service template. Add `remuda doctor`, `remuda status`, config validation, upgrade,
rollback, and idempotent uninstall. A Homebrew tap becomes worthwhile after the first signed preview
and rollback rehearsal; it is not a substitute for release artifacts.

### 3. A reproducible guest image

Publish the image recipe, immutable digest, compatibility metadata, minimum Tart/macOS versions,
disk budget, and fixture source. Automate build verification even if macOS licensing or registry
rules prevent unrestricted image redistribution. Never document a mutable image tag as the happy
path.

### 4. A conformance kit, not an SDK collection

Publish language-neutral request/response fixtures, failure cases, a process-level test driver, and
one small reference client. Let real consumers justify typed SDKs. The Elixir Attacca adapter can be
the first independent implementation without turning into a supported general Elixir SDK.

### 5. Operations people can trust

Expose build/protocol identity, state directory, provider health, capacity, image/disk evidence,
active sessions, cleanup intent, orphan candidates, and safe next actions. Destructive cleanup must
support dry-run and name exact resources. Public receipts should show failures and cleanup, not only
happy-path screenshots.

### 6. A credible real-world case study

After the bounded Attacca canary is stable, publish an architecture-neutral case study:

- what reliability logic the old integration had to own;
- which responsibilities remained in the orchestrator;
- response-loss and restart behavior;
- startup/reattach/cleanup timings;
- orphan, duplicate, and secret-scan results;
- limitations and migration/rollback procedure.

Avoid claims about production scale that the public receipts cannot reproduce.

## Release sequence

### Preview 0 — evaluator release

- honest README and limitations;
- one-command temporary Mock demo with automatic cleanup;
- contributor fixtures on GitHub-hosted CI;
- source build plus checksummed preview archives;
- no claim of production Tart workload support.

### Preview 1 — physical Tart release

- signed/notarized binaries where feasible;
- digest-pinned guest launcher/relay image contract;
- two consecutive public physical receipts;
- install/launchd/doctor/status/uninstall path;
- stable protocol capability and build identity;
- explicit supported-host matrix.

### Preview 2 — integrator release

- language-neutral conformance corpus and compatibility policy;
- exact response-loss/restart examples;
- bounded Attacca canary and case study;
- one release-to-release upgrade and rollback receipt;
- protocol deprecation window and security response policy.

### v0.2 release candidate

- all required guarantee-ledger rows closed at their real evidence layer;
- independent evaluator completes Mock and physical quickstarts using public artifacts;
- zero known orphan/duplicate/secret leakage in the supported matrix;
- maintainer triage policy, changelog, issue templates, and release playbook;
- at least three small contributor tasks backed by deterministic fixtures.

## Documentation information architecture

Keep one reading route for each audience:

1. README: problem, boundaries, two-minute example, evidence status.
2. Installation: binary, launchd, upgrade, rollback, uninstall.
3. Quickstarts: Mock first; Tart separately and honestly gated.
4. Concepts: attempt, session, readiness, attach, workspace, cleanup.
5. Integrator guide: replay, lookup, reconnect, stop ordering, typed failures.
6. Operator runbook: doctor, status, drain, orphan inspection, recovery.
7. Contributor guide: fixtures, test layers, receipt rules, release process.
8. Reference: protocol, guest-image contract, compatibility policy, threat model.

The large internal roadmap should not be the page a new user must read to run the tool.

## Community and maintenance plan

- label issues by user journey and evidence layer, not only crate/module;
- provide `good first issue` tasks that run without Tart;
- require a regression fixture and public guarantee reference for lifecycle changes;
- publish a short monthly compatibility/physical-receipt status until v0.2;
- state supported macOS/Tart/image versions and how long the previous preview is accepted;
- use discussions for provider proposals, but require a demonstrated workload before adding one;
- document telemetry as opt-in only; prefer local structured diagnostics and user-attached receipts.

## Product metrics

| Metric | Preview target |
|---|---|
| Clean-checkout Mock success | at least 90% in automated pristine runs |
| Median Mock time to first lifecycle | at most 10 minutes |
| Physical quickstart after cached image | at most 30 minutes |
| Consecutive capacity-one physical runs | at least 2 per release candidate |
| Duplicate workload/VM for one attempt | 0 |
| Orphan VM after documented cleanup window | 0 |
| Forbidden secret-marker occurrences | 0 |
| Claims linked to a command/test/current receipt | 100% |
| Integrator conformance scenarios passing | 100% of the supported profile |
| External evaluation | one person not involved in implementation before v0.2 RC |

Stars, downloads, and contributor counts are useful trend signals after the product path works. They
are not release gates and must not displace reliability evidence.

## Explicit growth constraints

Until the Tart and Attacca reference paths are repeatably green, do not add a central scheduler,
second production provider, web UI, general remote shell, artifact service, broad SDK family,
dynamic plugin system, or separate repositories. Each expands security and support surface without
improving the first supported outcome.

## Immediate next actions

1. Close the four P0 workload/restart contradictions in the gap analysis.
2. Produce the first digest-pinned guest relay fixture and physical receipt.
3. Turn the current release workflow skeleton into an install/upgrade/rollback rehearsal.
4. Publish the compatibility corpus before writing the Attacca adapter.
5. Run the bounded Attacca canary and convert its evidence into the integrator guide and case study.
