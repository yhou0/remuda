# Evaluation receipts

Each phase or physical-provider run stores a dated receipt in this directory. Do not
record secret payloads, complete credential paths, or raw workload bytes.

```md
# Receipt: <scenario or phase>

- Timestamp (UTC):
- Git commit and dirty-state note:
- Build artifact digest:
- Protocol version:
- Provider and version:
- Image reference and digest (if applicable):
- Host class / physical-host identifier (non-secret):
- Test layers executed (L0–L4):
- Scenario IDs from the guarantee ledger:
- Inputs and configured limits (redacted):
- Result and typed failures observed:
- Restart/fault injected:
- Cleanup evidence: provider absence, reaped process, released capacity, workspace-preservation check:
- Secret-marker scan scope and zero-occurrence result:
- Controlled-guard-negative result:
- Follow-up decision: advance / repeat / block, with owner:
```

L3 and L4 receipts must name the actual provider/image and physical-host test run. A
mock or fake-executable receipt cannot close a physical guarantee.
