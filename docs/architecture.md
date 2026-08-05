# Remuda architecture

## v0.1 boundary

Remuda begins as a host-local daemon rather than a central scheduler. A caller selects
a host from its own configuration, then talks to that host's `remudad` over a Unix
domain socket (or an SSH-forwarded Unix domain socket). This preserves a simple trust
model: no exposed daemon port and no required service to operate.

The daemon owns the only admission path. It validates the request, verifies exact
capabilities, counts active capacity, and only then asks a provider to create a
resource. If capacity is unavailable, no VM, token, or provider side effect is created.

## State and reconciliation

The durable session record is authoritative. A provider's `list()` result is evidence
used after a daemon restart to find a record that claims an active resource which no
longer exists. The daemon may mark that record failed; it must not manufacture a second
resource for the same immutable attempt.

```text
Provisioning -> Running -> Stopping -> Destroyed
      |              |          |
      +-----------> Failed <---+

Running -> Draining -> Relocating -> Running
                   \-> Evicted
```

The lower branch is reserved for future host draining and preemptible capacity. Tart
does not use it in v0.1, but declaring it now avoids protocol breakage when an EC2 or
host-maintenance provider needs push-based interruption events.

## Provider boundary

Providers report their capability set, run non-secret doctor checks, create and destroy
resources, list provider reality, and surface events. A provider returns the guest
working directory after it creates a session. Clients must consume that returned value;
they must not reconstruct a second guest path.

The core crate keeps dependencies deliberately narrow: SHA-256 is used only for durable
attachment-token verifiers. Concrete transport, SQLite, and Tart integrations remain at focused
boundaries, keeping the contract quick to audit and suitable for mock-backed regression tests.

## Security posture

The daemon binds only to a local UDS. Remote access is expected to use SSH UDS forwarding.
Long-lived credentials remain outside the VM. The current Mock boundary accepts a bounded,
short-lived bootstrap payload through the UDS request, retains it only in daemon memory, and
records only redacted metadata. A physical guest delivery channel and its mode-`0600` file remain
future work; neither design permits a secret in argv, logs, or an ambient per-command environment.
