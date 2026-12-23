# Changelog

All notable changes to NOVA Explorer are documented in this file.
The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/)
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [1.0.0] — 2026-12-22

First public release. All eight development phases are complete.

### Added

- **Window & shell** — dark/light/gray themes, resizable sidebar,
  status bar with live version, keyboard-first focus model.
- **Navigation** — real directory listing, breadcrumbs, back/forward/
  up/refresh, natural sort by name/date/size/kind, address bar
  (Ctrl+L), home and drives.
- **File operations** — copy/cut/paste with conflict dialogs,
  rename, trash (Windows Recycle Bin via `SHFileOperationW`, freedesktop
  trash on Linux), permanent delete with confirmation, new folders,
  asynchronous progress UI, undo-friendly safety rules (never silently
  overwrite or delete).
- **Tabs & views** — pinned tabs with drag reordering, tab context
  menu, grid and details views, async preview panel (Alt+P),
  dual-pane layout (Ctrl+Shift+D).
- **Search** — background filename index with instant ranked search,
  filters (`ext:`, `size:`, `after:`/`before:`), Enter opens a result,
  Esc returns to the folder.
- **Archives** — ZIP/TAR browsing (including `.tar.gz`/`.tar.bz2`)
  with natural member ordering, double-click extraction.
- **Library** — Recent (MRU) and Favorites, desktop shortcuts for
  pinned paths, file/folder properties dialog, settings UI
  (theme, default view, confirmations, startup folder).
- **Performance** — benchmark harness, warm-cache listing of 50k
  entries ≈ 71 ms, search ≤ 1.4 ms over 500 shown results, peak RSS
  ≈ 24–31 MB (Phase 7 optimizations: kind-sort comparison table,
  ~2× faster; allocation-free natural compare).
- **Release engineering** — application icon and Windows version
  resources (VERSIONINFO, embedded manifest), portable mode
  (`NOVA-Explorer.portable` marker), NSIS installer, portable ZIP,
  SHA-256 checksums, GitHub Actions release workflow (prepared).

### Security & privacy

- No network access, no telemetry, no ads, no accounts.
- Configuration stored only on disk (see README "Configuration").
- Trash operations use OS-native mechanisms; permanent deletion
  requires explicit confirmation.

### Fixed

- Natural ordering treats `file2` before `file10` everywhere
  (listing, search results, archive members).

[1.0.0]: https://github.com/your-org/nova-explorer/releases/tag/v1.0.0
