# Contributing to NOVA Explorer

Thanks for your interest in contributing! This document explains how to
work on the project so every change stays verifiable.

## Ground rules

- **Keep the project buildable at all times.** A change that breaks
  `cargo build` or `cargo test` is not done.
- **Never fake results.** Tests, benchmarks and screenshots in this
  repository are real artifacts; do not hard-code expected outputs or
  skip failing checks.
- **Explain every warning.** The tree builds with zero warnings; if you
  introduce one, fix it or document why it is unavoidable.
- **Do not change the stack or licenses casually.** Adding a dependency
  requires a permissive license (MIT/Apache-2.0/BSD/Zlib/ISC/CC0 family;
  file-level copyleft such as MPL-2.0 must be justified in
  `THIRD_PARTY_NOTICES.md`) and a note in the changelog.
- **No telemetry, no network access, no ads** — ever.
- **Protect user data.** Any operation that destroys or overwrites data
  needs confirmation or a trash/undo path.

## Development setup

Linux (development and CI):

```
sudo apt install build-essential pkg-config libfontconfig-dev \
  libwayland-dev libxkbcommon-dev libxcb1-dev libxkbcommon-x11-dev libvulkan1
cargo run
```

Windows: rustup + Visual Studio Build Tools (C++ workload) + Windows SDK,
then `cargo run --release`.

## Verifying a change

Run the full gate before opening a PR:

```
cargo build                          # zero warnings
cargo test                           # all unit + integration tests
bash scripts/interaction-test.sh     # 87 driven UI checks under Xvfb
cargo run --bin bench                # optional: performance table
```

`interaction-test.sh` needs `xdotool`, `imagemagick`, `python3`+PIL and
`Xvfb`; it drives the real binary and asserts pixel-level state changes.

## Style

- Rust edition 2024, `rustfmt` defaults, idiomatic error handling
  (`Result`, no `unwrap` in library code outside tests).
- UI strings are plain English, concise, sentence case.
- Comments explain *why*, not *what*.
- Keep platform-specific code behind `#[cfg(windows)]` /
  `#[cfg(unix)]` with a cross-platform fallback.

## Pull requests

1. One logical change per PR; include tests for behavior changes.
2. Update `CHANGELOG.md` under an `Unreleased` heading.
3. Screenshots of UI changes go in `docs/`.
4. Describe how you verified the change (commands + results).

## Reporting bugs

Use the issue tracker. Include OS version, app version (status bar),
reproduction steps and, if relevant, the log output
(`RUST_LOG=debug` on Linux/macOS, `RUST_LOG=debug` on Windows cmd).

Security issues: see [SECURITY.md](SECURITY.md) — report privately,
never in a public issue.
