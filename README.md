# NOVA Explorer

A fast, modern file manager for Windows, written in Rust with
[GPUI](https://gpui.rs) (Zed's GPU-accelerated UI framework).

> **Status: v1.0.0 — all eight phases complete.** A full-featured
> file manager: navigation and sorting, copy/cut/paste with conflict
> dialogs, trash and confirmed permanent delete, pinned tabs with drag
> reordering, grid/details views, async preview (Alt+P), dual-pane
> (Ctrl+Shift+D), background-indexed instant search with filters,
> ZIP/TAR archive browsing, Recent/Favorites, properties and a
> settings UI — plus a benchmarked, memory-lean core (~24–31 MB peak
> RSS; 50k-entry listing ≈ 71 ms warm). Covered by **108 automated
> tests** and an **87-step pixel-driven UI test**. See
> [DEVELOPMENT.md](DEVELOPMENT.md) for the verified progress log and
> [CHANGELOG.md](CHANGELOG.md) for the release contents.

## Design principles

- **No accounts, no telemetry, no ads, no cloud** — the app never talks to
  the network and never uploads your files.
- **No admin rights** for ordinary file browsing.
- **Never block the UI thread** with directory enumeration or file I/O.
- **Never silently overwrite or delete** user data.
- Inspiration only: [Arke](https://github.com/Koimsurai/Arke) informed the
  feature vision; NOVA Explorer is an original codebase with its own identity.

## Feature roadmap

| Phase | Scope | Status |
| --- | --- | --- |
| 1 | Foundation: window, layout, sidebar, themes, tabs | ✅ done |
| 2 | Navigation, directory listing, sorting, breadcrumbs | ✅ done |
| 3 | File operations: copy/cut/paste/rename/delete + progress | ✅ done |
| 4 | Tabs advanced, grid/details views, preview, dual-pane | ✅ done |
| 5 | Search + background filename index | ✅ done |
| 6 | Archives, recent/favorites, shortcuts, properties, settings UI | ✅ done |
| 7 | Benchmarks, memory & large-directory optimization | ✅ done |
| 8 | Icon, installer, portable build, release | ✅ done |

## Building

### Windows (primary target)

1. Install [rustup](https://rustup.rs) and the **latest stable Rust**:
   ```
   rustup update stable
   ```
2. Install **Visual Studio Build Tools** with *Desktop development with C++*
   (MSVC) and the **Windows SDK** — GPUI requires them.
3. Build and run:
   ```
   cargo run --release
   ```
   Release binary: `target\release\nova-explorer.exe`

### Linux (development / CI)

System dependencies (Debian/Ubuntu):

```
sudo apt install build-essential pkg-config libfontconfig-dev \
  libwayland-dev libxkbcommon-dev libxcb1-dev libxkbcommon-x11-dev libvulkan1
```

Then:

```
cargo run
```

A GPU (or Mesa software Vulkan driver, e.g. `mesa-vulkan-drivers`) and a
graphical session are required to show a window.

### Tests

```
cargo test                 # 108 unit tests (lib + integration)
bash scripts/interaction-test.sh   # 87 driven UI checks under Xvfb
cargo run --bin bench      # large-directory / memory benchmark table
```

## Installing & downloading (Windows)

Release artifacts (generate locally with the scripts below, or download
from the GitHub Releases page once published):

| File | What it is |
| --- | --- |
| `NOVA-Explorer.exe` | Standalone application — run it anywhere. |
| `NOVA-Explorer-Setup.exe` | NSIS installer (Start-menu + desktop shortcut + Add/Remove Programs entry). |
| `NOVA-Explorer-Portable.zip` | Bundle with a `NOVA-Explorer.portable` marker so configuration stays next to the exe. |
| `SHA256SUMS.txt` | SHA-256 checksums for all three. |

Verify a download before running it:

```
sha256sum -c SHA256SUMS.txt          # Linux/macOS (Git Bash)
certutil -hashfile NOVA-Explorer.exe SHA256   # Windows cmd
```

### Building the release artifacts yourself

```
# 1. cross-compile for Windows from Linux (llvm-mingw + rust windows-gnu)
bash scripts/windows-release-build.sh
# 2. package exe + portable zip + NSIS installer + checksums
bash scripts/package-release.sh
# artifacts land in dist/
```

On Windows with MSVC: `cargo build --release`, then
`makensis installer\nova.nsi` for the installer.

## Portable mode

Keep the file `NOVA-Explorer.portable` next to `NOVA-Explorer.exe`
(the portable ZIP ships with it). While that marker exists, the
configuration file is `NOVA-Explorer.config` **in the same folder**
instead of `%APPDATA%\NOVA\config`. Delete the marker to return to
the normal per-user location. Nothing else is written outside the
application folder (deletions still go through the OS trash).

## Configuration

| Mode | Location |
| --- | --- |
| Installed / normal | `%APPDATA%\NOVA\config` (Windows) · `$XDG_CONFIG_HOME/nova-explorer/config` (Linux) |
| Portable (marker present) | `NOVA-Explorer.config` beside the executable |

## Repository layout

```
src/
  main.rs          — binary entry point
  app/             — root view, application state, window setup
  ui/              — shell regions: toolbar, sidebar, tabs, content,
                     status bar, theme, buttons, text input, icons
  navigation/      — per-tab history, breadcrumbs
  filesystem/      — real OS queries: home dir, drives, platform
  operations/      — file operations engine (Phase 3)
  search/          — search (Phase 5)
  indexing/        — background filename index (Phase 5)
  thumbnails/      — async thumbnails (Phase 4)
  preview/         — preview panel (Phase 4)
  archive/         — archive browsing (Phase 6)
  tabs/            — tab model
  settings/        — user preferences
  windows/         — Windows-specific integration (cfg-gated)
  database/        — SQLite persistence (Phase 6)
  utils/           — shared helpers
tests/             — integration tests
assets/icons/      — embedded SVG icon set
```

## Privacy

NOVA Explorer stores settings locally, performs no telemetry, makes no
network requests, and never transmits file names or contents anywhere.

## License

MIT — see [LICENSE](LICENSE). Dependencies were reviewed for the 1.0.0
release (664 crates, all permissive; details in
[THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md)). GPUI and friends
remain under their own licenses (Apache-2.0/MIT).
