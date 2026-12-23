# Security Policy

## Reporting a vulnerability

Please report security issues **privatively** via the repository's
security advisory feature (GitHub → *Security* → *Report a
vulnerability*) or by contacting the maintainers directly. Do **not**
open a public issue.

Include: a description of the issue, steps to reproduce, affected
version (status bar) and platform, and the impact you believe it has.

We aim to acknowledge reports within 72 hours and to provide a fix or
mitigation timeline with the reporter before any public disclosure.

## Supported versions

| Version | Supported |
| --- | --- |
| 1.0.x | ✅ current |

## Security model

NOVA Explorer is a local desktop application with a deliberately
minimal attack surface:

- **No network access.** The application performs no HTTP/DNS/socket
  communication of any kind: no telemetry, no analytics, no update
  checks, no ads.
- **No accounts, no cloud.** There is no server component; your file
  names and contents never leave the machine.
- **Local configuration only.** Settings are a plain-text file in the
  per-user config directory (or beside the executable in portable
  mode). It contains no secrets.
- **Least privilege.** The app runs as the current user; it never
  requests elevation. Moving/renaming within accessible locations and
  OS-native trash are used instead of privileged helpers.
- **Destructive operations are gated.** Permanent deletion requires an
  explicit confirmation; overwrite during copy/paste requires an
  explicit conflict resolution; nothing user-visible is destroyed
  silently.
- **Input handling.** Paths come from the filesystem or the address
  bar and are handled as data — no shell interpolation. The Windows
  "open with default application" path invokes `cmd /c start` with the
  file path passed as a single quoted argument.

## Dependency policy

Dependencies are pinned in `Cargo.lock` and reviewed for license and
maintenance (see `THIRD_PARTY_NOTICES.md`). Update them regularly and
run the full test gate (`cargo test`, `scripts/interaction-test.sh`).

## Known limitations

- The archive browser reads (and on extract, writes) archives without
  a sandbox; extracting hostile archives can write unexpected file
  layouts inside the chosen destination — this matches the behavior of
  mainstream archive tools but is not a hardened extractor.
- The Windows build embeds a manifest requesting per-monitor DPI
  awareness; it does not request admin privileges.
