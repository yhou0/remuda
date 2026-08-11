# Remuda v2 conformance corpus

This is the language-neutral, public fixture root for the Remuda v2 control protocol. Fixtures
are UTF-8 JSON with a final LF byte; when a `frame_hex_path` is present, the file contains the
exact four-byte unsigned big-endian payload length followed by those JSON bytes in lowercase hex.
The initial corpus pins both the Hello request and its successful typed identity response frame
(negotiated version, limits, supported operations, and non-secret build identity).

The manifest pins each fixture with SHA-256. Consumers should validate the checksum before parsing,
compare typed outcomes (never evidence prose), and treat every fixture as non-secret test data.
This BASE-03/CF-01/CF-03 slice freezes Hello negotiation and identity (including an incompatible
version negative), a declared-workload StartSession request, one typed Doctor capacity error,
closed-schema/correlation negatives, and a decision scenario for each published consumer outcome.
Ten process-level lifecycle scenarios are
also published for the Mock daemon boundary.

Run the reference decoder from the workspace root:

```text
cargo run -p remuda-conformance -- decode-only
```

It validates the manifest version, relative fixture confinement, checksums, exact request and
Hello-identity response frames, the declared typed parse/error outcomes, and the public typed
decision mapping. It does not start a daemon in this L0 mode.

Run the first UDS-backed scenario mode with:

```text
cargo run -p remuda-conformance -- mock-daemon
```

It validates the corpus first, then uses the real `remudad` UDS connection handler with
`MockProvider`. The pinned capacity scenario proves the second StartSession produces a typed
`capacity_busy` response, while the author-actionable scenario proves an immutable idempotency-key
conflict returns `idempotency_conflict`; neither creates another provider resource.

To exercise the process boundary with a built daemon binary:

```text
cargo build -p remudad
cargo run -p remuda-conformance -- mock-daemon-process target/debug/remudad
```

This mode starts `remudad serve --provider mock` for incompatible Hello rejection before any
session allocation, capacity, immutable replay, StartSession response-loss replay, daemon
restart/replay, StopSession response-loss replay, binary attach, and attach reconnect.
It also rejects wrong AttachSession credentials and attempt identities before any workload bytes
are delivered.
It reads public `PS` output to confirm exactly one durable session is retained where applicable;
response loss deliberately abandons the first response, while restart terminates the first process
and reuses only its state directory. Attach credentials are runtime-only and its public fixture
contains only opaque non-secret bytes. It uses a
short, process-owned `/tmp/rcp-*` directory because macOS UDS paths are length-bounded, and removes
only that owner-only (`0700`) directory when the child is reaped.
