# Security policy

## Reporting a vulnerability

Please do not open a public issue for a suspected vulnerability. Until a dedicated
security contact is published, report it privately to the repository owner through the
email address on their GitHub profile, including a minimal reproduction and impact.

We aim to acknowledge reports within seven days and will coordinate a fix and disclosure
timeline with the reporter.

## Scope

Security-sensitive areas include daemon transport, session isolation, artifact path
handling, credential injection, provider command construction, and lifecycle cleanup.
The project is pre-release; interfaces may change quickly while these boundaries are
hardened.
