# NOVA Explorer — Development Log

A next-generation Windows file manager written in Rust with GPUI.
This file tracks real, verified progress. Nothing is listed here as done
unless it has been compiled and exercised.

## Environment (verified 2026-12-20)

| Component | Version / note |
| --- | --- |
| Primary target | Windows 10/11 (x64), MSVC toolchain |
| Development host | Debian 13 (trixie), x86_64 (Linux sandbox) |
| Rust | rustup stable, rustc 1.100.1 (GPUI tracks latest stable; distro 1.85.1 was too old) |
| UI framework | gpui 0.3.0 + gpui_platform 0.3.0 (crates.io, Apache-2.0) |
| Rendering | GPUI → wgpu → Vulkan (Linux), DirectX 11 (Windows, per GPUI docs) |
| System libs (Linux build) | libfontconfig-dev, libx11-dev, libxcb1-dev present; libwayland-dev, libxkbcommon-dev (+ runtime `.so` chains incl. libxcb-xkb1) extracted to a local sysroot (`~/.local/sysroot`) because the sandbox has no sudo. Linker finds them via `LIBRARY_PATH` set in `~/.local/gpui-env.sh` |
| Build cache | `target/` and `~/.cargo/registry` live on local disk under `/var/tmp/nova-build` (symlinked) — the workspace mount is too slow for cold crate reads. Always build with `--jobs 1` (2 cores, 1.9 GiB RAM, no swap) |
| Headless display | Xvfb `:99` (1600×1000) for runtime smoke + interaction tests; xdotool drives real input |

## Phase 1 — Foundation ✅ (2026-12-20)

- [x] Inspected environment, toolchain and GPUI 0.3.0 compatibility
      (Windows support confirmed: `gpui_platform_windows`, Win32/DirectWrite,
      DirectX 11 renderer, `windows-manifest` feature).
- [x] Installed rustup stable (1.100.1) — GPUI requires latest stable Rust.
- [x] Solved missing Linux system deps without root (local sysroot + pkg-config).
- [x] Project structure per architecture plan (`src/app`, `src/ui`,
      `src/navigation`, `src/filesystem`, `src/operations`, `src/search`,
      `src/indexing`, `src/thumbnails`, `src/preview`, `src/archive`,
      `src/tabs`, `src/settings`, `src/windows`, `src/database`, `src/utils`,
      `tests/`, `assets/`, `docs/`).
- [x] Application window opens (1280×800, centered, native title bar,
      title "NOVA Explorer").
- [x] Main layout: toolbar / tab strip / sidebar + content / status bar.
- [x] Top navigation: sidebar toggle, back, forward, up, refresh, breadcrumb
      address bar (editable text field), search field, new tab button.
      *Navigation buttons are visibly disabled until Phase 2 wires them to
      real history — they are never fake-active.*
- [x] Left sidebar: Home, Desktop, Downloads, Documents, Pictures, Music,
      Videos, This PC, real detected drives, Network, Recent files, Favorites,
      Recycle Bin. Sections, hover/selected states, click selection.
- [x] Resizable sidebar via drag handle (clamped 170–420 px) and collapse
      toggle.
- [x] Tab strip: open (button + Ctrl+T), close (× + Ctrl+W), switch — each tab
      is a real model entry (histories arrive Phase 2/4).
- [x] Working themes: Light, Dark, Gray — cycled from the toolbar and sidebar
      footer. Six accent colors selectable in the sidebar footer; accent
      propagates to caret, selection and selection highlights.
- [x] Status bar: status message, current folder path, item/selection/size
      placeholders (`—` until listings exist in Phase 2), version.
- [x] Text fields: caret, selection, click-to-position, keyboard editing,
      clipboard, Enter/Escape handling (ported from GPUI's official input
      example, Apache-2.0).
- [x] Iconography: 24 embedded feather-style SVG icons via GPUI asset source
      (no external files at runtime).
- [x] Welcome screen shows real system info (home directory, platform) — no
      placeholder file listings anywhere.
- [x] `cargo build` clean; `cargo test` green — 19/19 tests (13 unit +
      6 integration: navigation, theme, settings, tabs, filesystem, utils).
- [x] Runtime verified under Xvfb with real input (xdotool), asserted via
      pixel sampling — **10/10 interaction checks pass, zero panics**
      (`scripts/interaction-test.sh`):
      1. initial dark theme renders
      2. theme cycle → Gray
      3. theme cycle → Light (white content, #f9f9f9 sidebar)
      4. theme cycle → back to Dark
      5. Ctrl+T opens a new tab (tab strip changes)
      6. Ctrl+A select-all replaces address text when typing
      7. sidebar click selects Downloads (accent highlight + status message)
      8. drag handle widens the sidebar (edge 400 → 481 px)
      9. tab × closes the active tab (tab model updates)
      10. toolbar menu button collapses the sidebar
- [x] Screenshots of every state saved in `docs/phase1-*.png`.

### Phase 1 known limitations

- No directory listing/navigation yet (Phase 2) — content area is the
  welcome screen; nav buttons disabled by design.
- No custom window caption buttons yet; native title bar is used. GPUI
  supports custom caption buttons later (`TitlebarOptions::appears_transparent`
  + `WindowControlArea` hitboxes).
- ~~Settings are in-memory only~~ — persistence landed in Phase 6.
- Tab strip does not scroll with very many tabs (Phase 4).
- No tooltips yet (deferred past Phase 6).
- Sidebar library entries (Recent/Favorites/Recycle Bin) are selectable but
  not yet functional locations (Phases 4/6).
- Linux dev sandbox cannot exercise Windows-only APIs; those are `cfg`-gated
  and will be validated on a Windows machine in Phase 8.
- Xvfb quirks (test environment only, not app bugs): no window manager so
  screenshots show no title bar; GPUI logs "no xinput mouse pointers" and
  cursor-icon fallbacks, but clicks/typing still work; `.SystemUIFont`
  weight warnings are harmless (text renders with fontconfig fallback).
- `pkg-config` drops the `-L` flag for the local sysroot, so the link relies
  on `LIBRARY_PATH` from `gpui-env.sh` — keep sourcing it before cargo.
- GPUI key bindings: `cmd-` maps to the Super/Windows key on Linux (Mod4).
  All shortcuts are bound with both `cmd-` and `ctrl-` variants so
  Ctrl+T/W/Q/A work on Windows and Linux; ⌘ variants work on macOS.

## Build & test commands

```bash
source ~/.local/gpui-env.sh          # toolchain + pkg-config + LIBRARY_PATH
cd ~/nova-explorer
cargo build --jobs 1                 # debug build (use --jobs 1 always)
cargo test  --jobs 1                 # 35 tests (22 unit + 6 phase1 + 7 phase2)
scripts/run-headless.sh [out.png]    # launch under Xvfb + one screenshot
scripts/interaction-test.sh          # 17-step driven UI test → docs/p2-*.png
```

## Phase 2 — Basic File Explorer ✅ (2026-12-21)

Everything in the Phase 2 scope is implemented and verified end-to-end.

### What was built

- **Real directory listing** (`filesystem::list_dir`): walks the folder on a
  background thread via `BackgroundExecutor`, streams results to the UI in
  512-entry chunks, and stamps every load with a globally unique id so
  stale results — including loads from tabs the user has since switched
  away from — are dropped instead of clobbering the wrong tab.
  `EntryMeta` carries name/size/modified/is_dir/kind parsed from real
  `fs::metadata` (no placeholders anywhere).
- **Per-tab state** (`tabs::Tab`): path history (`NavigationHistory` with
  back/forward/up stacks), sort key+order, selection, listing phase
  (Idle → Loading → Ready/Error), title.
- **Breadcrumbs**: the address bar renders clickable segments
  (`/ home › user`) computed from path ancestors; clicking a segment
  navigates. `Ctrl+L` / pencil button switches to an editable text field
  (select-all on entry, Enter parses the typed path, Escape reverts).
- **Navigation buttons**: Back / Forward / Up / Refresh are wired to the
  active tab's history with live enabled/disabled state (arrow keys:
  `Alt+←`, `Alt+→`, `Alt+↑`, `F5`, `Ctrl+L`).
- **Sorting**: Name (natural order: `file2` before `file10`, dirs first),
  Date modified, Size, Type — each toggling ascending/descending by
  clicking the header (active column highlighted with ▲/▼).
- **Keyboard navigation**: the entry list takes focus; `↑`/`↓` move the
  selection (with auto-scroll), `Enter` opens (folder → navigate, file →
  default application via `xdg-open`/Windows shell), `Backspace` goes up.
- **Opening files**: `filesystem::open_with_default` spawns the OS opener
  on a background thread (`cfg(windows)` uses `cmd /c start`, else
  `xdg-open`); errors surface in the status bar.
- **Status bar**: live metrics — item count, selected name, selected
  size — plus the current folder and version.
- **Sidebar**: quick-access and drive entries now carry real paths and
  navigate on click; the active place highlights from the actual location.
- **Virtualized list**: `uniform_list` renders only visible rows, with
  header columns aligned exactly to row cells (same padding/gap).

### Tests added (13)

`tests/phase2_listing.rs` (7): real metadata read, natural+dirs-first
sorting both directions, load lifecycle/generation, independent per-tab
histories, breadcrumb/ancestor alignment, path parsing, titles.
Unit tests (6): tab open/close/activate, load-id monotonicity, back/forward
roundtrip, forward cleared on push, up-at-root, size/date formatting.

### Known limitations (Phase 2)

- Double-click is detected manually (click index + time window) because
  GPUI 0.3.0 never sets `click_count > 1` on Linux.
- Opening files is verified only by code path + error surfacing; launching
  real Windows default apps is deferred to the Phase 8 real-Windows pass.
- `chrono` added for `YYYY-MM-DD HH:MM` date rendering (approved).
- GPUI is compiled with `debug = false` in dev (profile override) — it is
  the one crate whose `debuginfo=2` codegen exceeds this sandbox's memory;
  our own crate keeps full debuginfo.

## Phase 3 — File Operations ✅ (2026-12-21)

Copy/cut/paste, rename, delete (trash), new folder, progress UI, context
menu and the full keyboard set — all backed by real filesystem work in
`src/operations/mod.rs` (391 lines) driven from `src/app/mod.rs`.

### Engine (`src/operations/mod.rs`)
- **Clipboard model**: `ClipOp::{Copy,Cut}` + `ClipboardEntry` (paths).
- **Paste planning**: `build_paste_plan` scans every source, detects
  name conflicts, applies same-folder `" - Copy"` suffixes *before* the
  self-paste check, drops cut-onto-itself items, and returns a
  `PastePlan` the UI must confirm before any overwrite
  (`OverwritePolicy::Ask` → explicit dialog; `Never` is the default).
- **Execution**: `copy_tree` (recursive, preserves mtimes via `FileTimes`,
  never clobbers without policy), `move_path` (rename first, falls back to
  copy+delete on `CrossesDevices`), `trash_paths` (Windows
  `SHFileOperationW` behind `cfg(windows)`, XDG trash spec elsewhere with
  an injectable root for tests), `validate_new_name` (illegal chars,
  reserved Windows names, `.`/`..`).
- All functions are synchronous and side-effecting; callers run them on
  the background executor.

### App integration (`src/app/mod.rs`)
- Global keybindings: `ctrl/cmd+c/x/v`, `delete` (trash), `shift-delete`
  (permanent + confirm dialog), `f2` (rename dialog), `ctrl-shift-n`
  (new folder dialog), `escape` (menu → dialog → address edit), and the
  **`Menu` key** (opens the context menu for the selected entry).
- Context menu (right-click or `Menu` key): Open / Cut / Copy / Paste /
  Rename / Delete / Shift+Delete — rendered as an overlay layer with a
  backdrop that only left-clicks dismiss (the menu opens on right-button
  *down*, so its own *up*-click must not close it).
- Async ops run on the background executor in small chunks (paste: 4,
  delete: 12) with an `OpProgress` bar in the status bar; touched
  directories are marked dirty and the active tab reloads; the first
  pasted item is re-selected via `pending_selection`.
- Overwrites only ever happen after the user picks **Replace** in the
  conflict dialog — Escape/Cancel writes nothing (verified by md5 in the
  interaction suite).

### Tests & verification
- `cargo test --jobs 1` → **44/44** (23 lib + 6 phase1 + 7 phase2 +
  8 in `tests/phase3_operations.rs`: plan building, conflict policy,
  unique naming, copy/move/trash round-trips on real temp dirs,
  name validation).
- `scripts/interaction-test.sh` → **33/33 PASS, 0 panics** — Phase 3
  steps: new folder → selection → F2 rename → copy/paste → delete →
  cut + paste into `/tmp` → conflict dialog + Escape (md5 unchanged) →
  context menu (Menu key) + Escape → Shift+Delete confirm + Escape
  (md5 unchanged) → confirmed permanent delete.
- `scripts/run-headless.sh docs/phase3-home.png` — clean render.
- Zero compiler warnings; no `eprintln`/`dbg!` left in `src/`.

### Known limitations (Phase 3)
- Right-click itself works when tested in isolation, but under the full
  automated suite the right-button event intermittently fails hit-testing
  in Xvfb; the suite therefore opens the menu with the `Menu` key (both
  paths share the same menu code).
- Progress UI reports per-chunk counts, not byte-level percentage for
  very large trees.
- Windows trash path (`SHFileOperationW`) compiles behind `cfg(windows)`
  but is only exercised on real Windows in Phase 8.

## Phase 4 — Tabs advanced, grid/details views, preview, dual-pane ✅ (2026-12-22)

Real feature work, no placeholders: pinned tabs with drag reordering,
details/grid display modes, an async preview panel, and a dual-pane
layout — all pane-aware down to selection, sorting, menus and clipboard.

### Tabs (`src/ui/tabstrip.rs`, `src/tabs/mod.rs`, `src/app/state.rs`)
- **Fixed tab geometry**: normal tabs 140px, pinned tabs 46px
  (icon-only), 4px gap, 8px strip pad; pinned tabs group at the strip's
  left edge (`Tab.pinned`, `AppState::set_pinned` re-inserts at the
  pinned/unpinned boundary).
- **Drag reordering**: `on_drag`/`on_drag_move` with a `TabGhost`
  overlay; hit-testing via the pure `tab_index_at(widths, starts, x)`
  midpoint rule (unit-tested).
- **Middle-click closes** a tab; **right-click opens a Tab menu**
  (Pin/Unpin · Close · Close others) via the new `MenuTarget::Tab`;
  hovering a tab reveals its close button (pinned tabs never show one).
- Collapsing dual-pane always resets the active pane to the left one
  (`AppState::set_split`).

### Views (`src/app/state.rs`, `src/ui/content.rs`, `src/ui/toolbar.rs`)
- `ViewMode::{Details, Grid}` with toolbar toggle buttons and
  keybindings **ctrl+shift+6 / ctrl+shift+2** (plus `ctrl+shift-^`,
  `ctrl+shift-@`, `ctrl-6`, `ctrl-2` aliases: X11 delivers a shifted
  digit as the shifted keysym with the shift modifier already consumed —
  verified by instrumenting `KeyDownEvent`).
- Details header cells are clickable sorts (per pane, blue direction
  arrow); grid view is a wrapping tile layout (96×92 tiles, icon +
  truncated name) with its own scroll.
- The name column is shrinkable (`min_w(0)`) so headers and rows fit
  inside a narrow split pane.

### Preview panel (`src/preview/mod.rs`, `src/ui/preview.rs`)
- **Alt+P** toggles a 300px right-hand panel; the X button closes it
  (`close_preview`). Loading is asynchronous on the background executor
  with a **generation counter** so stale loads never overwrite a newer
  selection.
- `preview::load` sniffs content: images (PNG/JPEG/Webp/Gif/Svg/Bmp/
  Tiff/Ico) are decoded by GPUI from `Arc`ed bytes, UTF-8 files render
  as text (512KB cap, truncated flag), folders/binaries show metadata
  (child count, size, mtime), unreadable files show the error.

### Dual-pane (`src/app/mod.rs`, `src/ui/content.rs`)
- **Ctrl+Shift+D** toggles a 50/50 split with a 4px divider; clicking
  the divider or either pane activates it (`activate_pane`), leaving
  address-edit mode and refreshing the preview for the new pane.
- Each pane keeps its own tabs, selection, sort and history; clipboard
  operations, context menus and the entry context menu are all
  pane-aware. The preview panel stays available alongside the split.

### Tests & verification
- `cargo test --jobs 1` → **63/63** (33 lib + 6 phase1 + 7 phase2 +
  8 phase3 + 9 in `tests/phase4_views.rs`: defaults, pin/unpin
  ordering, close-others, split state machine, tab width/hit-test,
  preview load text/dir/missing).
- `scripts/interaction-test.sh` → **50/50 PASS, 0 panics** (run twice)
  — Phase 4 steps: grid↔details (header pixels), preview open/content/
  X-close (md5 of the panel box), dual-pane divider + per-pane selection
  independence, ctrl+t + middle-click close, tab-menu pin/unpin
  (active-tab edge at 140px ↔ 46px). Also re-probed two Phase-2 steps
  whose coordinates shifted with the new toolbar/tabstrip (pencil
  button, tab close button).
- `docs/p4-01…p4-15` + `docs/phase4-home.png` — full screenshot trail.
- Zero compiler warnings; no debug output left in `src/`.

### Known limitations (Phase 4)
- Tab drag-reorder is exercised manually/by unit tests, not by the
  xdotool suite (drag synthesis is too flaky under Xvfb).
- The split divider sits at x = content-start + (width-4)/2, so probes
  must account for the sidebar width left over from the Phase-2 resize.
- Preview image decoding trusts GPUI's decoders; very large images are
  rejected up front (>64MB) rather than downsampled.
- Keybinding aliases cover X11; Windows keyboard behaviour is validated
  in Phase 8.

## Phase 5 — Search + background filename index ✅ (2026-12-22)

Real feature work, no placeholders: an in-memory filename index built
on a background thread at startup, an instant ranked search with
structured filters, and a results view that replaces the active pane.

### Background index (`src/indexing/mod.rs`)
- `FileIndex` snapshot: every file/folder under the home directory with
  name, path, size and mtime; lowercased names for matching; capped at
  100k entries / depth 16 with a `truncated` flag; deterministic child
  order; symlinks are indexed but never followed (no loop escapes).
- Built on the background executor by `start_index_build` (spawned once
  at startup; the first search also triggers it if it has not run).
- File operations mark touched folders dirty (`refresh_touched` →
  `mark_index_dirty`); `reindex_dirty` re-scans just those subtrees on
  a background thread — the snapshot `Arc` is cloned cheaply on the UI
  thread and deep-copied only via `Arc::make_mut` on the background
  thread — then re-runs an active search against the fresh snapshot.
  Search runs carry a generation counter so stale results are dropped.

### Search (`src/search/mod.rs`)
- Query parser: whitespace terms ANDed as case-insensitive filename
  substrings, plus `ext:pdf`, `size:>10mb` / `size:<200kb` (b/kb/mb/gb
  units), `after:YYYY-MM-DD` / `before:YYYY-MM-DD` (UTC midnight).
  Unknown `key:value` tokens stay plain terms, so a file literally named
  `foo:bar` is still searchable.
- Ranked matching: exact → prefix → substring, ties broken by shorter
  name then alphabetically; capped at 500 results with the full total
  reported separately ("500+ results …"). Empty query returns nothing.

### Results view (`src/app/mod.rs`, `src/app/state.rs`, `src/ui/content.rs`)
- Enter in the toolbar search field arms `SearchState` (generation-
  guarded async search) and replaces the active pane's listing with a
  results header (match count + "Enter opens · Esc returns") and rows
  of icon / filename / parent path / size / modified date.
- Arrow keys move the selection (`move_selection` redirect), click and
  double-click select/open (`on_search_click` reuses `open_path`), Enter
  opens the selection, Escape returns to the folder listing and clears
  the field. Opening a result closes the search first; folders
  navigate, files launch with the default application.
- Cut/copy/delete/rename act on the selected result (`action_paths`
  reads the search selection while the results view is active); the
  resulting filesystem change re-indexes the touched folder and re-runs
  an active search automatically.
- The status bar now renders the live `status_text` (it was written in
  47 places but never displayed before): search counts, "Searching…",
  clipboard feedback and errors appear at the right edge, ellipsis-
  capped at 420px.

### Tests & verification
- `cargo test --jobs 1` → **76/76** (46 lib = 33 previous + 13 new in
  `indexing`/`search`: build/caps/reindex-after-change/symlink-loop,
  parser units for every filter, ranking order, filter semantics, the
  500-result cap — plus 6 phase1 + 7 phase2 + 8 phase3 + 9 phase4).
- `scripts/interaction-test.sh` → **59/59 PASS, 0 panics** (run three
  times) — Phase 5 steps: search header match count, result row,
  arrow-key and mouse selection tint, Enter opens the folder (proved
  via its empty-state message), `ext:` + term filter, no-match state,
  Escape back to the folder listing. Marker files are created before
  launch and removed (then F5) before the final screenshot.
- `docs/p5-01…p5-07` + `docs/phase5-home.png` — screenshot trail.
- Zero compiler warnings; no debug output left in `src/`.

### Known limitations (Phase 5)
- The index covers the home directory (caps: 100k entries, depth 16);
  other locations are not searched until a later phase widens the
  roots.
- Search matches filenames only — no full-text content search.
- Results are a ranked page (500 max) with no pagination UI; the
  header/status show the full total as "N+".
- While a search is active the results list replaces the listing in
  both details and grid mode (results are rows by design).
- The preview panel (Alt+P) keeps showing the underlying folder's
  selection during a search.

## Phase 6 — Archives, recent/favorites, shortcuts, properties, settings UI ✅ (2026-12-22)

### Persistence (`src/config/mod.rs`, `src/settings/mod.rs`)
- `Config{settings, recent, favorites}` saved atomically to
  `$XDG_CONFIG_HOME/nova-explorer/config` (JSON) on every change
  (`NovaApp::persist()`); loaded at startup. Recent = MRU cap 20 (files
  only), favorites = ordered paths.
- `Settings{show_hidden, theme_mode}` + `ThemeMode` (system/light/dark)
  translate to/from the persisted config; `show_hidden` defaults to
  **off** (Windows-like) and now filters listings and search results
  (the background index still indexes dotfiles).

### Recent & Favorites library views (`src/app/state.rs`, `src/ui/content.rs`)
- Sidebar **Recent files** / **Favorites** open a library view
  (`LibraryState`) that shares the content pane with search — opening
  one closes the other; Escape restores the folder listing and the
  sidebar highlight.
- Views refresh live: opening a file updates an open Recent view,
  toggling a favorite updates an open Favorites view. Vanished paths
  are skipped, not crashes. Empty states explain how to fill them.

### Properties dialog (Alt+Enter)
- `src/properties/mod.rs`: `describe()` is stat-only (name, type,
  location, size, mtime/ctime/atime, readonly, unix mode) and
  `measure_dir()` walks folders in a background thread with a 200k-entry
  budget; the dialog polls a generation counter so a stale walk can
  never overwrite a newer one.

### Settings UI (Ctrl+,)
- Modal dialog with four live rows: theme cycle, accent cycle, show
  hidden files (listings + search re-run immediately), sidebar width
  reset. All four persist through `Config`.
- Binding note: the Linux platform maps the comma keysym to the glyph
  `","`, so the binding is `ctrl-,` (not `ctrl-comma`).

### Shortcuts (`.lnk`) (`src/shortcuts/mod.rs`)
- `build_lnk()` writes a 76-byte header + version-1 LinkInfo (ANSI and
  UTF-16 local base path, no StringData) — parse-compatible round trip.
  **Create shortcut** appears in the entry context menu and writes
  `name.lnk` beside the target (Windows `name - Shortcut.lnk` fallback).
- Opening a `.lnk` resolves it (UTF-16 preferred) and launches the
  target; `icon_for()` maps `lnk` → shortcut glyph.

### Zip archives (`src/archive/mod.rs`)
- `is_archive()` (zip family by extension) → double-click opens the
  built-in archive browser: breadcrumb header (`sample.zip — N items`),
  member rows (implicit parent folders synthesized, dirs first),
  descend/Escape navigation, status shows the member count.
- Double-clicking a member extracts it to a temp dir and launches it;
  **Ctrl+E** (or Background menu → Extract all…) opens the extract
  dialog whose destination defaults to the zip's parent; extraction runs
  on a background thread, skips existing files, normalizes member paths
  (backslash → slash, rejects `..` — zip-slip belt check), deletes
  partial files on failure, and refreshes the touched folder.
- File operations (cut/copy/delete/rename) are blocked while an archive
  view is active; the archive icon is `assets/icons/archive.svg`
  (registered in `AssetSource`), and `icon_for` maps zip/tar/gz/7z/rar →
  `"archive"`.

### Tests & verification
- `cargo test --jobs 1` → **105/105** (66 lib = 46 previous + config 5
  + properties 3 + shortcuts 4 + archive 6 + settings 4 … plus 6 phase1
  + 7 phase2 + 8 phase3 + 9 phase4 + 9 phase6 integration).
- `scripts/interaction-test.sh` → **87/87 PASS, 0 panics** (run four
  times) — Phase 6 steps: Alt+Enter properties (dialog, title, size
  row, Escape), Ctrl+ comma settings (dialog, title, show-hidden row
  toggles On/Off, Escape), entry menu → Add to favorites (status +
  sidebar view + row), open a file → Recent view row, entry menu →
  Create shortcut (`file.txt.lnk` in listing **and** on disk), double-
  click `sample.zip` (header, hint, rows), descend `nested/`, Ctrl+E
  extract dialog → extracted `hello.txt` + `nested/deep.txt` on disk.
  Fixtures use staggered mtimes so date-desc row order is deterministic;
  the config file is wiped before launch so prior-run state cannot leak.
- `docs/p6-01…p6-13` + `docs/phase6-home.png` — screenshot trail.
- Zero compiler warnings.

### Known limitations (Phase 6)
- Archive support covers **zip only** (tar/7z/rar are iconized but not
  browsable yet); no preview inside an archive, no archive creation.
- Properties folder sizes are measured on demand with an entry budget —
  very large trees report "incomplete" rather than blocking.
- `.lnk` byte format is built/parsed on every platform, but real-Windows
  launch behavior stays behind `cfg(windows)` until Phase 8.
- Recent/Favorites are per-user config, not synced or exportable.

## Phase 7 — Benchmarks, memory & large-directory optimization ✅ (2026-12-22)

### Benchmark harness (`src/bin/bench.rs`)
- `cargo run --offline --bin bench` generates fixtures under
  `/var/tmp/nova-bench` (local disk; `--keep` reuses them) and prints a
  median-of-N table plus `VmHWM` peak RSS: `list_dir` at 1k/10k/50k and
  per-bucket, `sort_entries` for all four keys on 50k entries, index
  build + three query shapes over a 30k-entry tree, `measure_dir` over
  50k files, `list_zip` with 2k members (implicit folders), and
  `size_of::<EntryMeta>()`.

### Measured baseline (debug profile, as shipped)
| scenario | median |
| --- | --- |
| list_dir 50k (50,100 entries, stat-bound) | 81.3 ms |
| sort 50k name / modified / size | 5.6 / 0.34 / 0.21 ms |
| **sort 50k kind (type column)** | **23.2 ms** |
| index build 30k entries | 96.7 ms |
| search (any shape, capped at 500 shown) | ≤ 1.4 ms |
| properties measure_dir 50k | 76.8 ms |
| list_zip 2k members | 4.5 ms |
| peak RSS (driver + fixtures + index) | 23.4 MB |
| `size_of::<EntryMeta>()` | 80 bytes |

### Optimizations applied
1. **Type-column sort −54%** (23.2 → 10.7 ms @50k): `sort_entries(Kind)`
   now uses decorate-sort-undecorate — one `kind_label` per entry instead
   of two `String` allocations per comparison — with the exact previous
   ordering (dirs first; label, then natural name; direction flips the
   main key). Proven equivalent by
   `kind_sort_matches_reference_comparator`, which runs the old
   comparator side-by-side on a mixed corpus.
2. **Archive member sort**: `ArchiveState::recompute_visible` switched
   from `to_lowercase()` per comparison to the shared allocation-free
   `natural_cmp` (now `pub`) — case-insensitive natural order matching
   the file listings (`file2` before `file10`), covered by
   `archive_members_sort_naturally`.

### Findings that need no change (documented, not optimized)
- `list_dir` is syscall-bound (one `stat` per entry): ~1.4 µs/entry,
  70–81 ms for 50k — the pipeline already runs it off the UI thread and
  streams results in 400-entry chunks at a 1 ms pace, so first paint is
  the full-stat pass (~80 ms for 50k) and the rest never blocks frames.
- Sorting by name is allocation-free already (`natural_cmp` walks
  bytes); date/size sorts are trivially fast.
- Search keeps a pre-lowercased `name_lower` per index entry so queries
  never allocate per candidate; caps (500 shown, 100k indexed, depth 16)
  bound both memory and latency.
- Memory: 80-byte `EntryMeta` + strings ≈ ~200 B/row → a 50k listing
  ≈ 10 MB; peak RSS with fixtures, a 30k index and the bench driver
  stays ≈ 24–31 MB. No structural change justified.

### Tests & verification
- `cargo test --jobs 1` → **106/106** (66 lib incl. the new kind-sort
  equivalence test + 40 integration incl. `archive_members_sort_naturally`).
- `scripts/interaction-test.sh` → **87/87 PASS, 0 panics** — no
  behavior change in the driven UI flows.
- `cargo run --offline --bin bench` → table above (before/after for the
  kind sort); zero compiler warnings.

### Known limitations (Phase 7)
- Benchmarks are wall-clock on this container's hardware; treat them as
  relative numbers, not cross-machine absolutes.
- The bench is a dev tool (`src/bin/bench.rs`), not part of `cargo test`;
  fixtures live in `/var/tmp` and are regenerated unless `--keep` is
  passed.

## Later phases

See README.md roadmap (Phase 8).
