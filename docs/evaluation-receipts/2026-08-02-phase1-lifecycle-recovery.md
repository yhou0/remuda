# Receipt: Phase 1 lifecycle recovery and stop convergence

- Timestamp (UTC): 2026-08-02T23:11:16Z
- Git state: dirty working tree on top of `b11b6bc`; this is local Mock/fake-provider evidence,
  not a physical Tart result.
- Build artifact digests: `remudad`
  `sha256:083518f58cbffdca5dec7b7ebdd160751168db5efd292f052045e67c3abdd8b4`;
  `remuda` `sha256:b8dd6fcfca52c915c8419c5308eec6448c83d466eecdec5bce35ddab76922c72`.
- Test layers: L0 lifecycle/reconciliation contracts plus the existing L1 daemon socket suite.
- Guarantee ledger: additional local evidence for G-09 and G-10.

## Implemented recovery contract

- Only provider-backed `Booting` and `Running` records are retained on restart. They have a
  public recovery path: attachment may still establish or reconnect the workload transport.
- Reconciliation compensates resource-backed `Accepted` (an impossible partial side effect),
  `Provisioning`, `GuestReady`, `Attaching`, `Attached`, `Draining`, `Relocating`, and `Stopping`
  records. These phases cannot safely reconstruct their lost in-memory stream, one-shot payload,
  or drain/relocation context.
- If a `Stopping` record's provider resource is already absent, reconciliation records
  `Destroyed` rather than `Failed` and marks any durable bootstrap delivery status `removed`.
  This closes the crash point between provider deletion and the final state-store write.
- Every capacity-consuming nonterminal state, including reserved `Relocating`, enters the same
  stop compensation path. `Evicted` is capacity-released and is idempotent-terminal for stop.

## Executed evidence

```text
rtk proxy cargo test --workspace
rtk cargo clippy --workspace --all-targets -- -D warnings
rtk git diff --check
```

Result: 114 tests passed; clippy reported no warnings and the diff check passed.

New regressions seed provider-backed durable records across every recovery-relevant phase, prove
that non-resumable restart phases destroy their Mock resource, prove that `Booting` and `Running`
remain intact, and prove the resource-absent `Stopping` case resolves to `Destroyed` with redacted
bootstrap removal. They also exercise stop from each capacity-consuming nonterminal state and
idempotent stop for `Evicted`.

Controlled negative before the fix: the incomplete-phase restart regression initially reported
zero reconciled records; extending it to drain/relocation and impossible Accepted-side-effect
records exposed the same hole. The provider-absent `Stopping` regression initially produced
`Failed`, and the relocation-stop transition initially failed validation. Each now passes only
through the corresponding compensation or state-table guard.

## Explicitly not claimed

No physical VM, provider event stream, checkpoint transfer, guest workload, guest bootstrap file,
or real host capacity observation was exercised. The `Draining`, `Relocating`, and `Evicted`
checks establish safe local state semantics only; their physical provider behavior remains a
Phase 2/3 requirement.
