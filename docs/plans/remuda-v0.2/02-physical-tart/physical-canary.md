# Physical Tart canary plan

Status: planned L3 gate

## Purpose

Prove the complete supported lifecycle on a real Mac and Tart image. Fake executables remain required
for determinism, but cannot close any test marked L3.

## Canary prerequisites

- release-candidate `remuda` and `remudad` build digests;
- immutable image digest and compatibility manifest;
- supported macOS architecture and Tart version;
- documented free-space minimum plus clone headroom;
- capacity configured to one;
- isolated state/socket/workspace directories created for the run;
- process, VM, disk, socket, and seeded-marker baseline captured;
- no unrelated running VM that can contaminate capacity or cleanup evidence.

Doctor must fail before allocation if any prerequisite is missing or mismatched.

## Happy-path sequence

1. Capture baseline host/Tart/process/disk/session evidence.
2. Start `remudad` from the release-candidate artifact.
3. Hello/Doctor and verify protocol/build/image/relay identity.
4. Start one immutable attempt with declared fixture workload and host-mounted workspace.
5. Verify private descriptor delivery and exact relay/workload readiness.
6. Attach, request identity and nonce, echo binary bytes, and write a workspace result.
7. Disconnect cleanly and verify session remains Running.
8. Reattach; verify identical nonce and byte integrity.
9. Restart `remudad`; exact lookup and reattach; verify identical nonce again.
10. Read/stat/list the result through the public workspace API and compare SHA-256.
11. Stop; verify relay/private descriptor/child/VM absence and workspace preservation.
12. Repeat the complete run with a new attempt and prove the capacity slot is reusable.
13. Capture final evidence and compare to baseline.

## Required negative canaries

| ID group | Injection | Required observation |
|---|---|---|
| PT identity | wrong session/attempt acknowledgement | zero workload bytes; cleanup converges |
| PT descriptor | truncated/oversized/expired descriptor | no child; no private residue |
| PT duplicate | second bootstrap for same/conflicting identity | same child or typed conflict; never two children |
| PT client | disconnect during silence and during output | declared detach semantics; same child on reconnect |
| PT daemon | kill after each durable launch/cleanup edge | recover/compensate without relaunch or orphan |
| PT provider | external VM stop/delete | typed terminal loss; no replacement |
| PT cleanup | fail relay stop, Tart stop, or Tart delete once | Stopping retains capacity and later retry converges |
| PT disk | lower free-space evidence below threshold | reject before clone |
| PT secret | seed unique marker in bootstrap | zero occurrences outside private guest target; zero after stop |

Destructive injections target only the canary's exact VM/session directories and must include
pre-resolved identifiers in the receipt.

## Evidence receipt

Each receipt records:

- date, commit, dirty-tree status, Rust toolchain, binary hashes;
- host model/architecture/macOS, Tart version;
- image reference/digest/manifest;
- capacity and free-space baseline/final;
- exact public commands or harness case IDs;
- session/attempt IDs with credentials redacted;
- startup, first-ready, attach, reattach, stop, and cleanup durations;
- fixture nonce and workspace result hash;
- process/VM/socket/private-file/marker counts before and after;
- expected and actual typed failure for every injection;
- unresolved observations and why they do not close a guarantee.

## Flake policy

- one failed canary invalidates the streak even if rerun passes;
- retry is permitted only after the failed artifact and root cause are recorded;
- timeout increases require evidence of the slow phase and remain phase-specific;
- physical tests must not depend on broad sleeps when a bounded observable condition exists;
- ignored or manually skipped rows appear as open in the receipt.

## Acceptance gate

- two consecutive happy-path runs on the same candidate;
- full restart/reconnect and required negative matrix on the candidate;
- zero second workload for one attempt;
- zero VM, relay, descriptor, child, socket, secret marker, or occupied slot after cleanup;
- workspace result remains available and correct after StopSession;
- published receipt can be repeated without repository-private knowledge.
