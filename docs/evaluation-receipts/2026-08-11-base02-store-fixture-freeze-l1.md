# Receipt: BASE-02 legacy store fixture freeze L1 slice

- Date: 2026-08-11
- Scope: five checked-in minimal source records cover `sessions.v1` through `sessions.v5`. The
  store test fixes each file's SHA-256 and verifies migration into `sessions.v6` leaves
  `durable_launch: None`, so a historical source cannot silently become a declared workload.
- Fixture checksums:

  | File | SHA-256 |
  |---|---|
  | `sessions.v1` | `d81366ee07f35f4e81f1476f3bfcaf4bf61e9ad7fbcbf40d0f6f849f453c32bc` |
  | `sessions.v2` | `d8cd893fe50260acfc4e571588c85ac474f36c7443a761a0519910f3c56b587b` |
  | `sessions.v3` | `944810dcd4f36c521520eb8ababab5f11f035df95e745b57fce14b0a62ca0af8` |
  | `sessions.v4` | `e10055a28cbb26d2a575149be4138886bb2273bcd8a3a9031902a3e060542e03` |
  | `sessions.v5` | `5e9e9d1357c7e3e13b83b515afd79947f86b2bc31f48296c311d2480ac43aec2` |

- Commands/results:
  - `cargo test -p remudad frozen_v1_through_v5_store_fixtures` passed.
  - `cargo test -p remudad` passed (109 tests across 15 suites).
  - `cargo clippy -p remudad --all-targets -- -D warnings` passed.
  - `cargo test --workspace` passed (163 tests across 21 suites).
- Not covered: a frozen v6 fixture, the v5 declared-workload rejection fixture, wire corpus
  freeze, restart recovery, or physical provider behavior.
