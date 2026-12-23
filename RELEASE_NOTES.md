# NOVA Explorer 1.0.0 — release description

> Draft for the GitHub release page. **Not published** — publication
> requires explicit maintainer approval.

---

**NOVA Explorer 1.0.0** is the first stable release of a fast, modern
file manager for Windows, written in Rust with
[GPUI](https://gpui.rs) (Zed's GPU-accelerated UI framework). Eight
development phases are complete; this tag is the release candidate.

## Highlights

- **Everything a daily driver needs** — navigation with breadcrumbs
  and history, natural sorting (name/date/size/kind), copy/cut/paste
  with conflict dialogs, rename, Recycle Bin trash, confirmed
  permanent delete, new folders, async progress UI.
- **Tabs done right** — pinned tabs with drag reordering, a tab
  context menu, grid & details views, an async preview panel
  (Alt+P) and dual-pane mode (Ctrl+Shift+D).
- **Instant search** — a background filename index answers as you
  type, with filters (`ext:`, `size:`, `after:`/`before:`), ranked
  results, Enter to open, Esc to return.
- **Archives** — browse ZIP/TAR (incl. `.tar.gz`/`.tar.bz2`) in
  place with natural member ordering; extract with a double-click.
- **Library features** — Recent (MRU), Favorites, desktop shortcuts
  for pinned paths, a properties dialog and a real settings UI.
- **Lean and quick** — warm-cache listing of 50,000 entries ≈ 71 ms,
  search ≤ 1.4 ms, peak memory ≈ 24–31 MB; verified by an in-repo
  benchmark harness (`cargo run --bin bench`).
- **Private by construction** — no network access, no telemetry, no
  ads, no accounts. Settings live in a local file.

## Downloads

| File | SHA-256 (see SHA256SUMS.txt) | Notes |
| --- | --- | --- |
| `NOVA-Explorer-Setup.exe` | in `SHA256SUMS.txt` | Recommended. Start-menu + desktop shortcut, Add/Remove Programs entry. |
| `NOVA-Explorer-Portable.zip` | in `SHA256SUMS.txt` | Unzip anywhere; config stays next to the exe (`NOVA-Explorer.portable` marker included). |
| `NOVA-Explorer.exe` | in `SHA256SUMS.txt` | Standalone executable. |
| `SHA256SUMS.txt` | — | Verify before running: `sha256sum -c SHA256SUMS.txt`. |

Requirements: Windows 10/11 x64. No admin rights needed for normal
use (the installer writes to `Program Files` and per-user locations
only).

## Verification status (honesty note)

- Built and **unit/integration tested on Linux** (108/108 tests) and
  driven through an **87-step pixel-level UI test** under Xvfb.
- The Windows binaries in this release are **cross-compiled** with
  llvm-mingw and pass structural PE checks (architecture, embedded
  icon/version resources, manifest). The development environment has
  no Windows machine, so **behavior on actual Windows has not been
  executed** — the Windows-specific paths (Recycle Bin via
  `SHFileOperationW`, default-application open, `%APPDATA%` config,
  `.lnk` shortcuts) were reviewed field-by-field but not run.
  Please report issues; a CI workflow
  (`.github/workflows/windows-release.yml`) is prepared for a real
  Windows runner.

## Upgrade / install

Unzip the portable build, or run the installer. Configuration:
`%APPDATA%\NOVA\config` normally, `NOVA-Explorer.config` beside the
exe in portable mode (see README).

## Checksums

```
sha256sum -c SHA256SUMS.txt
```

## Credits

Inspiration: [Arke](https://github.com/Koimsurai/Arke) informed the
feature vision; NOVA Explorer is an original codebase. Built on GPUI
and the Rust ecosystem — see `THIRD_PARTY_NOTICES.md`.

## License

MIT — see `LICENSE`.
