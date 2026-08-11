# Receipt: R1 private launch descriptor — LD-03 codec L0 slice

- Date: 2026-08-11
- Git commit and dirty-state note: `ef81644` plus this uncommitted LD-03 codec, its tests, and
  the documentation updates.
- Scope: provider-private closed descriptor-v1 JSON, strict base64 bootstrap bytes, canonical
  representation, and one 4-byte big-endian stdin frame. This is not public `remuda-wire`.
- Bounds: 65,536 payload bytes; 16 JSON object/array levels; the decoder consumes exactly one
  descriptor frame and leaves subsequent bytes untouched for the application stream.
- Test layers executed: L0 module tests and daemon-crate Clippy. No fake guest process, Tart VM,
  daemon restart, or consumer claim is made.
- Commands/results: `cargo fmt --all`; `cargo test -p remudad launch_descriptor` (4 tests);
  `cargo clippy -p remudad --all-targets -- -D warnings` all passed.
- Controlled negatives: unknown schema field, over-depth JSON, non-canonical trailing byte,
  invalid base64, truncated prefix, and a declared 65,537-byte frame are rejected before a
  provider or child process exists.
- Stream-separation evidence: every chunk boundary across the encoded frame decodes correctly;
  a following `NUL` application byte remains unread after descriptor consumption.
- Not covered: delivery into a fixed guest relay, acknowledgement validation, permissions, replay,
  cleanup, or any physical behavior. These remain LD-04/LD-05.
