# Open-source adoption execution plan

Status: planned

## Outcome

Turn the proven Tart/Attacca runtime into a project that evaluators, integrators, operators, and
contributors can successfully use without private context.

## Documentation deliverables

| Audience | Required artifact | Validation |
|---|---|---|
| evaluator | two-minute product explanation and one-command Mock demo | pristine automated run |
| Mac developer | physical quickstart with image/disk/time expectations | independent supported Mac |
| integrator | protocol concepts, conformance kit, replay/reconnect/stop examples | independent client receipt |
| operator | install/config/status/drain/recovery/upgrade/rollback/uninstall runbook | operator lifecycle receipt |
| contributor | architecture map, fixtures, test layers, receipt template, scoped issue list | no-Tart first contribution |
| security reporter | threat model, supported versions, private disclosure and response policy | link/release review |

## Repository experience

- README leads with the one supported outcome and distinguishes Mock, fake Tart, physical, and
  Attacca evidence;
- `remuda demo` or equivalent leaves zero process/socket/state residue;
- `cargo test --workspace` remains meaningful without Apple hardware;
- physical tests are tagged, prerequisite-checked, and never silently counted as green;
- issue templates ask for build/protocol/image identity, typed failure, receipt-safe diagnostics, and
  secret redaction;
- PR template asks which guarantee/test IDs change and which evidence layer closes them;
- three or more `good first issue` tasks use deterministic fixtures and avoid protocol authority
  changes.

## Release communication

Each preview publishes:

- supported outcome and explicit non-goals;
- changes by user journey, not only crate;
- current L0-L4 evidence links;
- known limitations and open guarantee rows;
- supported macOS/Tart/image/protocol/store matrix;
- upgrade/rollback/uninstall instructions;
- security and compatibility notices;
- Attacca case-study update only when backed by current consumer receipts.

Do not use test count, stars, or “production-ready” language as a substitute for current physical
and consumer guarantees.

## Reference case study

After R7, publish a tracker-neutral Attacca case study covering:

1. reliability work previously owned by the bespoke runnerd integration;
2. final authority split between orchestrator and Remuda;
3. response-loss, both daemon restarts, reconnect, capacity, stop, and rollback behavior;
4. measured startup/attach/reconnect/cleanup timings;
5. duplicate/orphan/secret-scan results;
6. migration scope, retained runnerd capabilities, limitations, and rollback;
7. instructions for another orchestrator to run the same conformance corpus.

## Community operations

- monthly until v0.2 RC: refresh physical compatibility receipt or state why it is stale;
- triage issues by guarantee and evidence layer;
- label feature proposals `demonstrated-workload-required` when they expand runtime/security surface;
- document maintainer response windows and supported preview lifetime;
- keep telemetry opt-in; default diagnostics are local, structured, bounded, and user-controlled;
- publish a short decision record when deferring popular but out-of-scope features.

## Independent evaluation

Evaluator receives only public repository/releases and performs:

1. understand boundary/non-goals;
2. install or source-build;
3. complete Mock demo;
4. diagnose one injected failure;
5. complete physical quickstart where hardware is available;
6. inspect status and cleanly uninstall;
7. report elapsed time, unclear steps, unsafe assumptions, residue, and missing diagnostics.

Implementation maintainers may observe but cannot provide undocumented commands or private image
coordinates. Every intervention invalidates that step and becomes a documentation/UX task.

## Adoption metrics

Release gates:

- 100% supported claims link to command/test/current receipt;
- Mock median at most ten minutes in pristine runs;
- physical quickstart at most thirty minutes after image is locally available;
- one independent evaluator before v0.2 RC;
- zero forbidden secret markers, duplicate workloads, and orphan VMs in supported receipts;
- 100% supported conformance scenarios pass.

Trend metrics after Preview 1:

- successful release downloads vs checksum failures;
- documentation failure categories;
- external conformance runs;
- first-time contributor completion;
- issue response/resolution time;
- stars/downloads only as non-gating awareness indicators.

## Acceptance gate

- all audience reading routes exist and pass their validation;
- case study is reproducible and limitation-forward;
- release/support/compatibility/security policies are published;
- independent evaluator succeeds without private assistance;
- project growth does not add a second provider, scheduler, web UI, or broad SDK before the supported
  path is stable.
