//! Tab model shared with the UI (`app::state::AppState` owns the live tab
//! list). Each tab carries its own navigation history, directory listing and
//! selection so switching tabs restores exactly what was there.

use crate::{
    filesystem::{EntryMeta, SortKey, SortOrder, title_for_path},
    navigation::NavigationHistory,
};
use std::path::{Path, PathBuf};

/// State of a tab's directory listing.
#[derive(Clone, Debug, PartialEq)]
pub enum Listing {
    /// No listing started yet.
    Idle,
    /// A background read is in progress (entries may be streaming in).
    Loading,
    /// Listing fully applied.
    Ready,
    /// The last read failed.
    Error(String),
}

/// A single tab in the tab strip.
#[derive(Clone, Debug, PartialEq)]
pub struct Tab {
    pub id: usize,
    pub title: String,
    /// Per-tab back/forward/up history.
    pub history: NavigationHistory,
    /// Entries of the current folder (sorted).
    pub entries: Vec<EntryMeta>,
    pub listing: Listing,
    /// Index of the selected entry, if any.
    pub selected: Option<usize>,
    /// Active sort (column + direction).
    pub sort: (SortKey, SortOrder),
    /// Globally unique id of the last load; stale background results are
    /// dropped by matching this value (see `AppState::next_load_id`).
    pub generation: u64,
    /// Set when a file operation touched this folder while it was not the
    /// active tab — reloaded on activation.
    pub dirty: bool,
    /// Entry name to re-select once the current load finishes (keeps the
    /// selection across refreshes caused by file operations).
    pub pending_selection: Option<String>,
    /// Phase 4: pinned tabs render icon-only and group at the strip's left.
    pub pinned: bool,
}

impl Tab {
    pub fn new(id: usize, initial_path: impl Into<PathBuf>) -> Self {
        let path = initial_path.into();
        Self {
            id,
            title: title_for_path(&path),
            history: NavigationHistory::new(path),
            entries: Vec::new(),
            listing: Listing::Idle,
            selected: None,
            sort: (SortKey::Name, SortOrder::Asc),
            generation: 0,
            dirty: false,
            pending_selection: None,
            pinned: false,
        }
    }

    pub fn current_path(&self) -> &Path {
        self.history.current()
    }

    /// Begin a fresh load of the current path: drops the old listing and
    /// tags it with the caller-provided global load id so in-flight results
    /// for any other load (including other tabs) are dropped.
    pub fn begin_load(&mut self, load_id: u64) {
        self.entries.clear();
        self.selected = None;
        self.listing = Listing::Loading;
        self.generation = load_id;
    }
}
