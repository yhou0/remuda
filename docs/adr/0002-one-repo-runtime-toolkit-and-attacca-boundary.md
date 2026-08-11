# ADR 0002: one-repository runtime toolkit with a stable protocol boundary

- Status: accepted for the v0.2 release plan
- Date: 2026-08-06
- Decision owners: Remuda maintainers

## Context

Remuda contains reusable Rust domain code, a host-local daemon, a command-line client,
and a versioned Unix-socket protocol. Treating those pieces as separate products would
make the project harder to install and harder to evolve before there is a second real
consumer.

The first intended external consumer is Attacca/Symphony. Its control plane is Elixir and
currently talks to the Rust `symphony-runnerd` through a JSON-line Unix socket. It cannot
consume a Rust library directly. At the same time, moving all reliability into an
in-process library would weaken the daemon's role as the durable owner of sessions,
capacity, provider reconciliation, and cleanup.

## Decision

Remuda remains one repository and one Cargo workspace. The v0.2 product has one narrow
runtime story:

```text
Rust domain modules ──► remudad ──► versioned local protocol ◄── remuda CLI
                                      ▲
                                      └── Attacca/Symphony adapter
```

The public product surfaces are:

1. `remudad`: the recommended production boundary and the sole host-local lifecycle owner.
2. `remuda`: the reference CLI, diagnostic tool, and scriptable protocol client.
3. The versioned protocol: the cross-language compatibility boundary.

`remuda-core` and `remuda-wire` remain focused Rust workspace crates. They are reusable
implementation modules, but are not yet promised as a broad stable SDK family. A typed
Rust client crate may be extracted or published only after a real Rust consumer proves
that the CLI/protocol boundary is insufficient.

Attacca integration is a thin adapter outside the daemon authority boundary. It maps
Attacca's existing lifecycle vocabulary and retry semantics onto Remuda operations; it
does not embed `remudad`, create a second host owner, or move tracker/scheduler policy
into Remuda.

## Scope consequences

The v0.2 release does not include:

- a second repository for core, protocol, daemon, CLI, or Attacca integration;
- a general Rust SDK, multi-language SDKs, or a provider plugin marketplace;
- a central scheduler, host registry, remote shell service, or broad MCP server;
- a compatibility promise for internal crate APIs beyond the documented protocol.

GitHub Releases distribute the `remuda` and `remudad` binaries. crates.io publication is
deferred until a crate has a real supported consumer and a deliberate compatibility policy.

## Compatibility gate for Attacca

Before claiming Attacca compatibility, the adapter must prove:

- deterministic mapping from an Attacca dispatch/retry attempt to one Remuda attempt and
  idempotency key;
- response-loss and Attacca-restart reconciliation before a new start;
- `capacity_busy` wait/requeue with no local fallback;
- attach disconnect/reconnect without treating a client disconnect as session destruction;
- terminal StopSession evidence before Attacca performs its own workspace cleanup;
- a new immutable attempt after any provider side effect makes transparent replay unsafe.

These are compatibility tests over the public protocol, not tests of private Rust modules.

## Rejected alternatives

### Split repositories now

Rejected because the crates and daemon still change together and there is no independent
release cadence, maintainer group, or second consumer to justify cross-repository versioning.

### Pure library product

Rejected because an in-process caller cannot be the durable owner when the caller itself
restarts or disappears, and Attacca cannot link the Rust implementation directly.

### Daemon-only product

Rejected because the Rust modules should remain composable and the CLI is essential for
first-use discovery, diagnostics, and protocol conformance.

## Revisit conditions

Reconsider a repository split or a published client SDK only when at least one of these is
true:

- two independent consumers need the same client API;
- a component has an independent release and security review cadence;
- a separate maintainer community needs to depend on it without the daemon workspace;
- the protocol has a compatibility policy and conformance suite that can be versioned alone.
