//! Live application state owned by the root view.

use crate::archive::{self, ArchiveEntry};
use crate::config;
use crate::indexing::FileIndex;
use crate::operations::{ClipboardEntry, PasteItem};
use crate::preview::PreviewContent;
use crate::properties::PropertiesInfo;
use crate::{settings::Settings, tabs::Tab};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

/// Lifecycle of the background filename index.
#[derive(Clone, Debug, PartialEq)]
pub enum IndexStatus {
    /// Never started (the first search kicks it off).
    NotStarted,
    /// A background walk is running.
    Building,
    /// Snapshot available for searching.
    Ready,
    /// The walk failed (empty snapshot, retry on next search).
    Failed(String),
}

/// Search-results state shown in place of the active pane's listing.
#[derive(Clone, Debug, PartialEq)]
pub struct SearchState {
    /// True while the results view replaces the folder listing.
    pub active: bool,
    /// The query as typed.
    pub query: String,
    /// Ranked results (capped; see `total` for the full count).
    pub results: Vec<crate::filesystem::EntryMeta>,
    /// Total matches before the cap.
    pub total: usize,
    /// A query is running (index building or search in flight).
    pub loading: bool,
    /// Monotonic id — stale background results are dropped.
    pub generation: u64,
    /// Selected result row.
    pub selection: Option<usize>,
    /// (row, instant) of the last single click — double-click detection.
    pub last_click: Option<(usize, Instant)>,
}

impl Default for SearchState {
    fn default() -> Self {
        Self {
            active: false,
            query: String::new(),
            results: Vec::new(),
            total: 0,
            loading: false,
            generation: 0,
            selection: None,
            last_click: None,
        }
    }
}

/// Which library list is showing in place of the listing (Phase 6).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LibraryKind {
    Recent,
    Favorites,
}

impl LibraryKind {
    pub fn title(self) -> &'static str {
        match self {
            LibraryKind::Recent => "Recent files",
            LibraryKind::Favorites => "Favorites",
        }
    }
}

/// Recent/Favorites view replacing the active pane's listing — same row
/// presentation as search results (Phase 6).
#[derive(Clone, Debug, PartialEq)]
pub struct LibraryState {
    pub kind: LibraryKind,
    /// Entries with real paths (metadata re-stat'ed when the view opens).
    pub items: Vec<crate::filesystem::EntryMeta>,
    pub selection: Option<usize>,
    /// (row, instant) of the last single click — double-click detection.
    pub last_click: Option<(usize, Instant)>,
}

impl LibraryState {
    pub fn new(kind: LibraryKind, items: Vec<crate::filesystem::EntryMeta>) -> Self {
        Self {
            kind,
            items,
            selection: None,
            last_click: None,
        }
    }
}

/// Browsing view inside a ZIP archive (Phase 6): all members stay in
/// memory; `prefix` is the folder currently displayed ("" = archive root)
/// and `visible` is the derived listing for that folder.
#[derive(Clone, Debug, PartialEq)]
pub struct ArchiveState {
    /// The .zip file on disk.
    pub archive_path: PathBuf,
    /// Display name ("backup.zip").
    pub display_name: String,
    /// Every member of the archive.
    pub members: Vec<ArchiveEntry>,
    /// Current folder inside the archive ("" = root).
    pub prefix: String,
    /// Entries shown at the current level (dirs first, then files).
    pub visible: Vec<ArchiveEntry>,
    pub selection: Option<usize>,
    /// (row, instant) of the last single click — double-click detection.
    pub last_click: Option<(usize, Instant)>,
}

impl ArchiveState {
    /// Open an archive at its root listing.
    pub fn open(archive_path: PathBuf, members: Vec<ArchiveEntry>) -> Self {
        let display_name = archive_path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| archive_path.display().to_string());
        let mut state = Self {
            archive_path,
            display_name,
            members,
            prefix: String::new(),
            visible: Vec::new(),
            selection: None,
            last_click: None,
        };
        state.recompute_visible();
        state
    }

    /// Rebuild the visible listing for the current prefix: immediate
    /// child folders (explicit entries or implied by deeper paths) first,
    /// then immediate child files — alphabetical within each group.
    pub fn recompute_visible(&mut self) {
        let mut dirs: std::collections::BTreeMap<String, ArchiveEntry> =
            std::collections::BTreeMap::new();
        let mut files: Vec<ArchiveEntry> = Vec::new();
        for m in &self.members {
            let parent = m.path.rsplit_once('/').map(|(p, _)| p).unwrap_or("");
            if parent == self.prefix {
                if m.is_dir {
                    dirs.entry(m.name.clone()).or_insert_with(|| m.clone());
                } else {
                    files.push(m.clone());
                }
                continue;
            }
            // Deeper path: surface its first component under this level.
            let rest = if self.prefix.is_empty() {
                m.path.as_str()
            } else if let Some(r) = m.path.strip_prefix(&format!("{}/", self.prefix)) {
                r
            } else {
                continue;
            };
            if let Some((first, _)) = rest.split_once('/') {
                dirs.entry(first.to_string()).or_insert_with(|| ArchiveEntry {
                    path: if self.prefix.is_empty() {
                        first.to_string()
                    } else {
                        format!("{}/{}", self.prefix, first)
                    },
                    name: first.to_string(),
                    is_dir: true,
                    size: 0,
                    modified: m.modified,
                });
            }
        }
        self.visible = dirs.into_values().collect();
        // Natural, case-insensitive, allocation-free (matches listings).
        files.sort_by(|a, b| crate::filesystem::natural_cmp(&a.name, &b.name));
        self.visible.extend(files);
        self.selection = None;
        self.last_click = None;
    }

    /// Enter a sub-folder; returns false when it does not exist.
    pub fn descend(&mut self, name: &str) -> bool {
        let next = if self.prefix.is_empty() {
            name.to_string()
        } else {
            format!("{}/{}", self.prefix, name)
        };
        let exists = self
            .visible
            .iter()
            .any(|e| e.is_dir && e.name == name);
        if !exists {
            return false;
        }
        self.prefix = next;
        self.recompute_visible();
        true
    }

    /// Leave the current sub-folder; returns false at the root.
    pub fn go_up(&mut self) -> bool {
        match self.prefix.rsplit_once('/') {
            Some((parent, _)) => {
                self.prefix = parent.to_string();
                self.recompute_visible();
                true
            }
            None => {
                if self.prefix.is_empty() {
                    false
                } else {
                    self.prefix.clear();
                    self.recompute_visible();
                    true
                }
            }
        }
    }

    /// Breadcrumb text: "backup.zip / src / lib".
    pub fn breadcrumb(&self) -> String {
        if self.prefix.is_empty() {
            self.display_name.clone()
        } else {
            format!("{} / {}", self.display_name, self.prefix.replace('/', " / "))
        }
    }
}

/// Live data behind the Properties dialog: the stat result plus the
/// in-flight recursive measurement for folders (Phase 6).
#[derive(Clone, Debug, PartialEq)]
pub struct PropertiesState {
    pub info: PropertiesInfo,
    /// True while the folder size is being measured in the background.
    pub measuring: bool,
    /// Monotonic id — stale measurements are dropped.
    pub generation: u64,
}

/// What a right-click context menu is pointing at.
#[derive(Clone, Debug)]
pub enum MenuTarget {
    Entry(PathBuf),
    Background,
    /// A tab in the tab strip (pin / close actions).
    Tab(usize),
}

/// Open context menu state (window coordinates).
#[derive(Clone, Debug)]
pub struct MenuState {
    pub x: f32,
    pub y: f32,
    pub target: MenuTarget,
}

/// The modal dialog currently blocking the UI, if any.
#[derive(Clone, Debug)]
pub enum DialogKind {
    /// Create a new folder in the current directory.
    NewFolder,
    /// Rename an existing path (F2 / context menu).
    Rename { path: PathBuf },
    /// Shift+Delete confirmation — permanent, skips the trash.
    ConfirmDelete { paths: Vec<PathBuf> },
    /// Paste hit existing destinations; ask before writing anything.
    Conflict {
        items: Vec<PasteItem>,
        conflicts: Vec<usize>,
    },
    /// File/folder properties (Alt+Enter).
    Properties { path: PathBuf },
    /// Extract an open archive to a destination folder (Ctrl+E).
    Extract { archive: PathBuf },
    /// Settings UI (Ctrl+,).
    Settings,
}

/// Live progress of a running file operation (status bar).
#[derive(Clone, Debug)]
pub struct OpProgress {
    pub done: usize,
    pub total: usize,
    pub label: String,
}

/// How entries are displayed in a pane.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ViewMode {
    /// Classic details list with sortable columns (default).
    Details,
    /// Icon grid with wrapped tiles.
    Grid,
}

/// One side of the dual-pane layout: its own tab strip and active tab.
pub struct Pane {
    pub tabs: Vec<Tab>,
    pub active: usize,
}

impl Pane {
    fn new(id: usize, path: PathBuf) -> Self {
        Self {
            tabs: vec![Tab::new(id, path)],
            active: 0,
        }
    }

    pub fn tab(&self) -> &Tab {
        &self.tabs[self.active]
    }

    pub fn tab_mut(&mut self) -> &mut Tab {
        &mut self.tabs[self.active]
    }
}

/// State of the right-hand preview panel (Phase 4).
pub struct PreviewPanel {
    pub open: bool,
    /// Monotonic id guarding against stale background loads.
    pub generation: u64,
    pub loading: bool,
    pub content: PreviewContent,
    /// Path the current content was loaded for.
    pub target: Option<PathBuf>,
}

impl PreviewPanel {
    fn new() -> Self {
        Self {
            open: false,
            generation: 0,
            loading: false,
            content: PreviewContent::None,
            target: None,
        }
    }
}

/// Everything the shell needs to render: settings, panes and selection state.
pub struct AppState {
    pub settings: Settings,
    /// Left (0) and right (1) panes. Both exist from the start; pane 1 is
    /// only rendered while `split` is on.
    pub panes: [Pane; 2],
    /// Pane that owns the tab strip, address bar and file operations.
    pub active_pane: usize,
    /// True when both panes are visible side by side.
    pub split: bool,
    /// Global details/grid view mode (applies to both panes).
    pub view_mode: ViewMode,
    /// Right-hand preview panel.
    pub preview: PreviewPanel,
    /// Tab id currently under the mouse (drives close-button visibility).
    pub hovered_tab_id: Option<usize>,
    /// Id of the selected sidebar place (`home`, `downloads`, `drive-c`, …).
    pub selected_place: String,
    /// Text shown on the left of the status bar.
    pub status_text: String,
    /// Display label of the current location (sidebar place name).
    pub current_place_label: String,
    /// Path text shown in the address bar / status bar.
    pub current_path: String,
    /// True while the address bar shows the editable text field instead of
    /// breadcrumb segments (Ctrl+L / edit button toggles it).
    pub address_editing: bool,
    /// (pane, row index, instant) of the last single click — used to
    /// recognize double-clicks on entry rows (GPUI does not count clicks).
    pub last_entry_click: Option<(usize, usize, Instant)>,
    next_tab_id: usize,
    /// Monotonic id for directory loads — unique across all panes/tabs so a
    /// background load can find "its" tab even after a tab or pane switch.
    load_seq: u64,
    /// App clipboard (cut/copy) shared across tabs and panes.
    pub clipboard: Option<ClipboardEntry>,
    /// Modal dialog, if any.
    pub dialog: Option<DialogKind>,
    /// Open right-click menu, if any.
    pub menu: Option<MenuState>,
    /// Progress of the running file operation, if any.
    pub op_progress: Option<OpProgress>,
    /// Shared background filename index (Phase 5).
    pub index: Arc<FileIndex>,
    /// Index lifecycle (building / ready / failed).
    pub index_status: IndexStatus,
    /// Directories touched by file operations, waiting for a re-index.
    pub index_dirty: Vec<PathBuf>,
    /// A background re-index is in flight (dirty set accumulates).
    pub index_refreshing: bool,
    /// Search results view (Phase 5).
    pub search: SearchState,
    /// Persisted config: settings values, recent files, favorites.
    pub cfg: config::Config,
    /// Recent/Favorites view (Phase 6); None = normal listing.
    pub library: Option<LibraryState>,
    /// Properties dialog data (Phase 6); None = dialog closed.
    pub properties: Option<PropertiesState>,
    /// Open archive browsing view (Phase 6); None = not browsing.
    pub archive: Option<ArchiveState>,
}

impl AppState {
    pub fn new(home: String) -> Self {
        let path = PathBuf::from(&home);
        Self {
            settings: Settings::default(),
            panes: [Pane::new(0, path.clone()), Pane::new(1, path)],
            active_pane: 0,
            split: false,
            view_mode: ViewMode::Details,
            preview: PreviewPanel::new(),
            hovered_tab_id: None,
            selected_place: "home".to_string(),
            status_text: "Ready".to_string(),
            current_place_label: "Home".to_string(),
            current_path: home,
            address_editing: false,
            last_entry_click: None,
            next_tab_id: 2,
            load_seq: 0,
            clipboard: None,
            dialog: None,
            menu: None,
            op_progress: None,
            index: Arc::new(FileIndex::default()),
            index_status: IndexStatus::NotStarted,
            index_dirty: Vec::new(),
            index_refreshing: false,
            search: SearchState::default(),
            cfg: config::Config::default(),
            library: None,
            properties: None,
            archive: None,
        }
    }

    /// Allocate the next globally unique directory-load id.
    pub fn next_load_id(&mut self) -> u64 {
        self.load_seq += 1;
        self.load_seq
    }

    pub fn active_tab(&self) -> &Tab {
        self.panes[self.active_pane].tab()
    }

    pub fn active_tab_mut(&mut self) -> &mut Tab {
        self.panes[self.active_pane].tab_mut()
    }

    /// Read-only access to a pane's tab list.
    pub fn pane_tabs(&self, pane: usize) -> &[Tab] {
        &self.panes[pane].tabs
    }

    /// The tab strip shows the active pane's tabs.
    pub fn active_pane_tabs(&self) -> &[Tab] {
        &self.panes[self.active_pane].tabs
    }

    /// Find the tab a background load belongs to, in any pane.
    pub fn find_tab_mut(&mut self, generation: u64) -> Option<&mut Tab> {
        self.panes
            .iter_mut()
            .flat_map(|p| p.tabs.iter_mut())
            .find(|t| t.generation == generation)
    }

    /// Every tab across both panes (dirty marking, file-operation refresh).
    pub fn all_tabs_mut(&mut self) -> impl Iterator<Item = &mut Tab> {
        self.panes.iter_mut().flat_map(|p| p.tabs.iter_mut())
    }

    /// Switch the pane that owns the tab strip / address bar / operations.
    pub fn set_active_pane(&mut self, pane: usize) {
        debug_assert!(pane < 2);
        if self.active_pane != pane {
            self.last_entry_click = None;
        }
        self.active_pane = pane;
    }

    /// Open a new tab at the end of the active pane's strip and make it
    /// active.
    pub fn add_tab(&mut self) -> usize {
        let id = self.next_tab_id;
        self.next_tab_id += 1;
        let home = self.home_path();
        let pane = &mut self.panes[self.active_pane];
        pane.tabs.push(Tab::new(id, home));
        pane.active = pane.tabs.len() - 1;
        id
    }

    /// Close the tab with the given id (searches both panes). Closing the
    /// last remaining tab of a pane replaces it with a fresh one so a pane
    /// is never empty.
    pub fn close_tab(&mut self, id: usize) {
        let home = self.home_path();
        for (pi, pane) in self.panes.iter_mut().enumerate() {
            let Some(ix) = pane.tabs.iter().position(|t| t.id == id) else {
                continue;
            };
            if pane.tabs.len() == 1 {
                pane.tabs[0] = Tab::new(self.next_tab_id, home);
                self.next_tab_id += 1;
                pane.active = 0;
            } else {
                pane.tabs.remove(ix);
                if ix < pane.active {
                    pane.active -= 1;
                } else if ix == pane.active {
                    pane.active = pane.active.min(pane.tabs.len() - 1);
                }
            }
            if self.hovered_tab_id == Some(id) {
                self.hovered_tab_id = None;
            }
            // A tab id lives in exactly one pane; stop after the first hit.
            let _ = pi;
            return;
        }
    }

    pub fn activate_tab(&mut self, id: usize) {
        for (pi, pane) in self.panes.iter_mut().enumerate() {
            if let Some(ix) = pane.tabs.iter().position(|t| t.id == id) {
                pane.active = ix;
                self.active_pane = pi;
                self.last_entry_click = None;
                return;
            }
        }
    }

    /// Close every tab of the active pane except `id`.
    pub fn close_other_tabs(&mut self, id: usize) {
        let pane = &mut self.panes[self.active_pane];
        let Some(keep) = pane.tabs.iter().position(|t| t.id == id) else {
            return;
        };
        pane.tabs = vec![pane.tabs[keep].clone()];
        pane.active = 0;
        self.hovered_tab_id = None;
    }

    /// Move tab `id` to `target` index within its pane (drag reorder),
    /// keeping the active tab pointing at the same tab.
    pub fn move_tab(&mut self, id: usize, target: usize) {
        let pane = &mut self.panes[self.active_pane];
        let Some(from) = pane.tabs.iter().position(|t| t.id == id) else {
            return;
        };
        let target = target.min(pane.tabs.len() - 1);
        if from == target {
            return;
        }
        let active_id = pane.tabs[pane.active].id;
        let tab = pane.tabs.remove(from);
        pane.tabs.insert(target, tab);
        pane.active = pane.tabs.iter().position(|t| t.id == active_id).unwrap_or(0);
    }

    /// Pinning keeps a compact icon-only tab; pinned tabs are grouped at
    /// the strip's left edge (the boundary between pinned and unpinned).
    pub fn set_pinned(&mut self, id: usize, pinned: bool) {
        let pane = &mut self.panes[self.active_pane];
        let Some(ix) = pane.tabs.iter().position(|t| t.id == id) else {
            return;
        };
        if pane.tabs[ix].pinned == pinned {
            return;
        }
        let active_id = pane.tabs[pane.active].id;
        let mut tab = pane.tabs.remove(ix);
        tab.pinned = pinned;
        // Insert at the pinned/unpinned boundary.
        let boundary = if pinned {
            pane.tabs.iter().take_while(|t| t.pinned).count()
        } else {
            pane.tabs.iter().take_while(|t| t.pinned).count()
        };
        pane.tabs.insert(boundary, tab);
        pane.active = pane.tabs.iter().position(|t| t.id == active_id).unwrap_or(0);
    }

    fn home_path(&self) -> PathBuf {
        crate::filesystem::home_dir()
    }

    /// Show or hide the right-hand pane. Collapsing always returns focus
    /// to the left pane so no state points at a hidden pane.
    pub fn set_split(&mut self, split: bool) {
        self.split = split;
        if !split {
            self.active_pane = 0;
        }
    }

    // ── Phase 6: archive browsing ────────────────────────────────────────

    /// Open `path` (a ZIP) as the browsing view. Returns Err(message)
    /// when the archive cannot be read.
    pub fn open_archive(&mut self, path: PathBuf) -> Result<(), String> {
        let members = archive::list_zip(&path).map_err(|e| e.to_string())?;
        // One results view at a time.
        self.search = SearchState::default();
        self.library = None;
        self.archive = Some(ArchiveState::open(path, members));
        Ok(())
    }

    /// Close the archive view (Escape / navigation away).
    pub fn close_archive(&mut self) {
        self.archive = None;
    }

    // ── Phase 6: library views, favorites, recent ────────────────────────

    /// Open the Recent or Favorites view over the active pane.
    pub fn begin_library(&mut self, kind: LibraryKind) {
        let items = match kind {
            LibraryKind::Recent => self
                .cfg
                .recent
                .iter()
                .filter_map(|p| crate::filesystem::stat_entry(p))
                .collect(),
            LibraryKind::Favorites => self
                .cfg
                .favorites
                .iter()
                .filter_map(|p| crate::filesystem::stat_entry(p))
                .collect(),
        };
        self.library = Some(LibraryState::new(kind, items));
        self.search = SearchState::default(); // one results view at a time
    }

    /// Close the library view (Escape / navigation).
    pub fn reset_library(&mut self) {
        self.library = None;
    }

    /// Add/remove a favorite; returns true when it is now a favorite.
    pub fn toggle_favorite(&mut self, path: &std::path::Path) -> bool {
        let added = self.cfg.toggle_favorite(path);
        if let Some(lib) = &mut self.library
            && lib.kind == LibraryKind::Favorites
        {
            // Keep an open Favorites view in sync.
            lib.items = self
                .cfg
                .favorites
                .iter()
                .filter_map(|p| crate::filesystem::stat_entry(p))
                .collect();
            lib.selection = None;
        }
        added
    }

    /// Record a file open in the MRU list; refreshes an open Recent view.
    pub fn record_recent(&mut self, path: &std::path::Path) {
        self.cfg.push_recent(path);
        if let Some(lib) = &mut self.library
            && lib.kind == LibraryKind::Recent
        {
            lib.items = self
                .cfg
                .recent
                .iter()
                .filter_map(|p| crate::filesystem::stat_entry(p))
                .collect();
            lib.selection = None;
        }
    }

    // ── Phase 5: search ──────────────────────────────────────────────────

    /// Arm the results view for `query` and bump the generation so any
    /// in-flight search for a previous query is discarded.
    pub fn begin_search(&mut self, query: String) -> u64 {
        self.search.active = true;
        self.search.query = query;
        self.search.loading = true;
        self.search.selection = None;
        self.search.last_click = None;
        self.search.generation += 1;
        self.search.generation
    }

    /// Apply results if `generation` is still current. Returns true when
    /// the results were applied (false = stale, drop them).
    pub fn apply_search(
        &mut self,
        generation: u64,
        results: Vec<crate::filesystem::EntryMeta>,
        total: usize,
    ) -> bool {
        if !self.search.active || self.search.generation != generation {
            return false;
        }
        self.search.loading = false;
        self.search.results = results;
        self.search.total = total;
        true
    }

    /// Leave the results view and reset the query.
    pub fn reset_search(&mut self) {
        self.search = SearchState::default();
    }

    // ── Phase 4 accessors ────────────────────────────────────────────────

    /// Number of visible panes (1, or 2 while dual-pane is active).
    pub fn panes(&self) -> usize {
        if self.split { 2 } else { 1 }
    }

    pub fn active_pane(&self) -> usize {
        self.active_pane
    }

    pub fn is_split(&self) -> bool {
        self.split
    }

    pub fn view_mode(&self) -> ViewMode {
        self.view_mode
    }

    pub fn preview_open(&self) -> bool {
        self.preview.open
    }

    pub fn preview_loading(&self) -> bool {
        self.preview.loading
    }

    pub fn preview_content(&self) -> &PreviewContent {
        &self.preview.content
    }

    pub fn preview_target(&self) -> Option<&PathBuf> {
        self.preview.target.as_ref()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tabs_open_close_and_activate() {
        let mut state = AppState::new("/home/test".into());
        assert_eq!(state.active_pane_tabs().len(), 1);

        let b = state.add_tab();
        let c = state.add_tab();
        assert_eq!(state.active_pane_tabs().len(), 3);
        assert_eq!(state.active_tab().id, c);

        state.activate_tab(b);
        assert_eq!(state.active_tab().id, b);

        state.close_tab(b);
        assert_eq!(state.active_pane_tabs().len(), 2);
        // Active index slides down when an earlier tab closes.
        assert_eq!(state.active_tab().id, c);

        state.close_tab(c);
        assert_eq!(state.active_pane_tabs().len(), 1);
        assert_eq!(state.active_tab().id, state.active_pane_tabs()[0].id);
    }

    #[test]
    fn closing_last_tab_creates_a_fresh_one() {
        let mut state = AppState::new("/home/test".into());
        let only = state.active_tab().id;
        state.close_tab(only);
        assert_eq!(state.active_pane_tabs().len(), 1);
        assert_ne!(state.active_tab().id, only);
    }

    #[test]
    fn new_tab_starts_at_home_with_idle_listing() {
        let mut state = AppState::new("/home/test".into());
        let tab = state.active_tab();
        assert_eq!(tab.current_path(), std::path::Path::new("/home/test"));
        assert_eq!(tab.title, "test");
        assert!(matches!(tab.listing, crate::tabs::Listing::Idle));
        assert_eq!(tab.history.current(), std::path::Path::new("/home/test"));

        // Ctrl+T adds an extra tab at the real home directory (spec: new tab
        // opens Home) while the seeded tab keeps its own path.
        state.add_tab();
        let home = crate::filesystem::home_dir();
        assert_eq!(state.active_tab().current_path(), home.as_path());
        assert!(state.active_tab().current_path().exists());

        let g1 = state.next_load_id();
        let g2 = state.next_load_id();
        assert!(g2 > g1, "load ids must be globally monotonic");
    }

    #[test]
    fn clipboard_and_dialog_state_roundtrip() {
        use crate::operations::{ClipOp, ClipboardEntry};
        let mut state = AppState::new("/home/test".into());
        assert!(state.clipboard.is_none());
        assert!(state.dialog.is_none());
        assert!(state.menu.is_none());

        state.clipboard = Some(ClipboardEntry {
            op: ClipOp::Cut,
            paths: vec!["/tmp/a".into()],
        });
        state.dialog = Some(crate::app::state::DialogKind::NewFolder);
        state.menu = Some(crate::app::state::MenuState {
            x: 10.,
            y: 20.,
            target: crate::app::state::MenuTarget::Background,
        });
        state.op_progress = Some(crate::app::state::OpProgress {
            done: 1,
            total: 4,
            label: "Copying".into(),
        });

        assert_eq!(state.clipboard.as_ref().unwrap().paths.len(), 1);
        assert!(state.dialog.is_some());
        assert!(state.menu.is_some());
        assert_eq!(state.op_progress.as_ref().unwrap().total, 4);
    }

    #[test]
    fn panes_keep_independent_tabs_and_selection() {
        let mut state = AppState::new("/home/test".into());
        assert_eq!(state.active_pane, 0);
        assert!(!state.split);

        // Tab opened in the left pane stays there.
        let left_tab = state.add_tab();
        state.set_active_pane(1);
        assert_ne!(state.active_tab().id, left_tab);
        let right_tab = state.add_tab();
        assert_ne!(right_tab, left_tab);

        // Activate by id finds the pane that owns the tab.
        state.activate_tab(left_tab);
        assert_eq!(state.active_pane, 0);
        assert_eq!(state.active_tab().id, left_tab);

        // Closing a tab in one pane never touches the other.
        state.close_tab(left_tab);
        assert_eq!(state.pane_tabs(1).len(), 2);
    }

    #[test]
    fn move_tab_reorders_and_keeps_active_identity() {
        let mut state = AppState::new("/home/test".into());
        let a = state.active_tab().id;
        let b = state.add_tab();
        let c = state.add_tab();
        assert_eq!(state.active_tab().id, c);

        state.move_tab(c, 0);
        let order: Vec<usize> = state.active_pane_tabs().iter().map(|t| t.id).collect();
        assert_eq!(order, vec![c, a, b]);
        assert_eq!(state.active_tab().id, c, "active follows the moved tab");

        state.move_tab(a, 2);
        let order: Vec<usize> = state.active_pane_tabs().iter().map(|t| t.id).collect();
        assert_eq!(order, vec![c, b, a]);
    }

    #[test]
    fn pinning_moves_tabs_to_the_pinned_block() {
        let mut state = AppState::new("/home/test".into());
        let a = state.active_tab().id;
        let b = state.add_tab();
        let c = state.add_tab();

        state.set_pinned(b, true);
        let order: Vec<usize> = state.active_pane_tabs().iter().map(|t| t.id).collect();
        assert_eq!(order, vec![b, a, c]);
        assert!(state.active_pane_tabs()[0].pinned);

        // Pinning a second tab lands it after the first pinned one.
        state.set_pinned(c, true);
        let order: Vec<usize> = state.active_pane_tabs().iter().map(|t| t.id).collect();
        assert_eq!(order, vec![b, c, a]);
        assert!(!state.active_pane_tabs()[2].pinned);

        // Unpinning moves it to the front of the unpinned block.
        state.set_pinned(b, false);
        let order: Vec<usize> = state.active_pane_tabs().iter().map(|t| t.id).collect();
        assert_eq!(order, vec![c, b, a]);
        assert!(!state.active_pane_tabs()[1].pinned);
    }

    #[test]
    fn view_mode_and_preview_defaults() {
        let mut state = AppState::new("/home/test".into());
        assert_eq!(state.view_mode, ViewMode::Details);
        assert!(!state.preview.open);
        assert!(matches!(
            state.preview.content,
            PreviewContent::None
        ));
        state.view_mode = ViewMode::Grid;
        state.preview.open = true;
        assert_eq!(state.view_mode, ViewMode::Grid);
        assert!(state.preview.open);
    }
}
