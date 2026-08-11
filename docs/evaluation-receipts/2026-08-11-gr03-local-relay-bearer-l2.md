# Receipt: GR-03 local relay bearer admission L2 slice

- Date: 2026-08-11
- Scope: the deterministic local guest-relay fixture now accepts an attachment only when its raw
  session-scoped attach bearer matches the SHA-256 verifier in the immutable bootstrapped launch
  descriptor. A wrong bearer returns a typed unauthorized result before it can claim the one
  sequential attachment slot, start another child, or expose workload bytes.
- Commands/results:
  - `cargo test -p remudad local_relay --no-fail-fast` passed (6 focused tests) in the controlled
    environment; the sandbox forbids this suite's Unix-socket binding.
- Evidence: the sequential attach test checks wrong attempt, wrong bearer, unchanged `Ready` state,
  one exact successful attachment, busy refusal, detach, and reconnect to the original child PID.
- Not covered: physical guest implementation, private attach-frame parsing in the image, persistent
  endpoint behavior through Tart, daemon-restart reconciliation, or cleanup fault injection.
