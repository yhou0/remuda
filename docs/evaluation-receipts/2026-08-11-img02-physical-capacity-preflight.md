# Receipt: IMG-02 physical capacity preflight

- Date: 2026-08-11
- Scope: read-only physical-host feasibility check only; no VM, clone, image pull, state directory,
  or workspace mount was created.
- Commands/results:
  - `tart --version` returned 2.34.0 on arm64 macOS 26.4.
  - `tart list` returned one stopped OCI base:
    `ghcr.io/cirruslabs/macos-tahoe-base@sha256:a8e1c8305758643f513fdccdd829c2243687c60791083dea42f73f0b7aeb435c`,
    with Tart-reported 50 GiB disk size.
  - `df -h` for the workspace volume reported 29 GiB available at 97% use.
  - `cargo run -p remudad -- doctor --provider tart` passed; its Tart list check reported the same
    stopped OCI base.
- Result: insufficient dedicated free space for a safe clone/build of the known 50 GiB base. No
  physical fixture or v0.2 image claim is made.
- Required external change: provide additional dedicated storage, or approve a compatible smaller
  immutable base image; then re-run the planned image/physical gates.
