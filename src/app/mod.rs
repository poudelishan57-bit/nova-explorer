//! Root view of NOVA Explorer: owns application state, window setup, the
//! global action handlers and directory navigation (Phase 2). The layout
//! itself is assembled by `ui::shell`.

pub mod state;

use crate::{
    app::state::{
        AppState, DialogKind, IndexStatus, LibraryKind, MenuState, MenuTarget, OpProgress,
        PropertiesState, ViewMode,
    },
    archive,
    config,
    filesystem::{self, EntryMeta, SortKey},
    indexing::FileIndex,
    preview::{self, PreviewContent},
    properties,
    search,
    settings::Settings,
    shortcuts,
    operations::{self, ClipOp, ClipboardEntry, OverwritePolicy, PasteItem},
    tabs::Listing,
    ui::{
        icons::NovaAssets,
        shell,
        sidebar,
        text_input::{self, TextInput},
        theme::Theme,
    },
};
use gpui::{ScrollStrategy, UniformListScrollHandle, 
    App, Bounds, ClickEvent, Context, Entity, Focusable, FocusHandle, KeyBinding, QuitMode, Render,
    ScrollHandle, TitlebarOptions, Window, WindowBounds, WindowOptions, actions, prelude::*, px,
    size,
};
use gpui_platform::application;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

actions!(
    nova,
    [
        NewTab, CloseTab, Quit, Back, Forward, Up, Refresh, EditAddress, MoveSelectionUp, OpenContextMenu,
        MoveSelectionDown, OpenSelected, Escape, Cut, Copy, Paste, Delete, PermanentDelete,
        Rename, NewFolder, ViewDetails, ViewGrid, TogglePreview, ToggleSplit,
        Properties, SettingsUi, CreateShortcut, ExtractAll,
    ]
);

/// Entries pushed to the list per frame while a large folder streams in.
const LIST_CHUNK: usize = 400;
/// Max delay between chunks so the UI stays responsive but finishes quickly.
const CHUNK_PACE: Duration = Duration::from_millis(1);
/// Window in which a second click on the same row counts as a double-click.
const DOUBLE_CLICK: Duration = Duration::from_millis(400);

pub struct NovaApp {
    pub state: AppState,
    pub address_input: Entity<TextInput>,
    pub search_input: Entity<TextInput>,
    /// Shared text field for the rename / new-folder dialogs.
    pub dialog_input: Entity<TextInput>,
    pub sidebar_scroll: ScrollHandle,
    /// Scroll positions of the entry list, one per pane.
    pub content_scroll: [UniformListScrollHandle; 2],
    /// Scroll position of the preview panel's text body.
    pub preview_scroll: ScrollHandle,
    focus_handle: FocusHandle,
    /// Focus target of the file list — arrow keys, Enter and Backspace are
    /// bound to the `ContentList` key context around it.
    pub content_focus: FocusHandle,
}

impl NovaApp {
    fn new(cx: &mut Context<Self>) -> Self {
        let home = filesystem::home_dir_string();
        let cfg = config::load(&config::default_path());
        let mut state = AppState::new(home.clone());
        state.settings = Settings::from_config(&cfg);
        state.cfg = cfg;
        let theme = Theme::new(state.settings.theme_mode, state.settings.accent_index);

        let address_input =
            cx.new(|cx| TextInput::new(cx, "Enter or paste a path", &home, &theme));
        let search_input = cx.new(|cx| TextInput::new(cx, "Search", "", &theme));
        let dialog_input = cx.new(|cx| TextInput::new(cx, "", "", &theme));

        Self {
            state,
            address_input,
            search_input,
            dialog_input,
            sidebar_scroll: ScrollHandle::new(),
            content_scroll: [
                UniformListScrollHandle::new(),
                UniformListScrollHandle::new(),
            ],
            preview_scroll: ScrollHandle::new(),
            focus_handle: cx.focus_handle(),
            content_focus: cx.focus_handle(),
        }
    }

    /// Build and open the application window. Called once from `main`.
    pub fn init() {
        application()
            .with_assets(NovaAssets)
            .with_quit_mode(QuitMode::LastWindowClosed)
            .run(|cx: &mut App| {
                Self::bind_keys(cx);

                let bounds = Bounds::centered(None, size(px(1280.), px(800.)), cx);
                let opening = cx.open_window(
                    WindowOptions {
                        window_bounds: Some(WindowBounds::Windowed(bounds)),
                        titlebar: Some(TitlebarOptions {
                            title: Some("NOVA Explorer".into()),
                            ..Default::default()
                        }),
                        ..Default::default()
                    },
                    |_, cx| cx.new(|cx| NovaApp::new(cx)),
                );

                // Load the home folder and focus the file list once the
                // window exists.
                cx.spawn(async move |cx| {
                    let window = opening.await?;
                    cx.update(|cx| {
                        window.update(cx, |app, window, cx| {
                            app.load_current(window, cx);
                            window.focus(&app.content_focus, cx);
                            app.start_index_build(cx);
                            cx.activate(true);
                        })?;
                        anyhow::Ok(())
                    })
                })
                .detach_and_log_err(cx);
            });
    }

    fn bind_keys(cx: &mut App) {
        let mut bindings = vec![
            // Tabs / app
            KeyBinding::new("cmd-t", NewTab, None),
            KeyBinding::new("ctrl-t", NewTab, None),
            KeyBinding::new("cmd-w", CloseTab, None),
            KeyBinding::new("ctrl-w", CloseTab, None),
            KeyBinding::new("cmd-q", Quit, None),
            KeyBinding::new("ctrl-q", Quit, None),
            // Navigation (safe globally — no conflicts with text editing)
            KeyBinding::new("alt-left", Back, None),
            KeyBinding::new("alt-right", Forward, None),
            KeyBinding::new("alt-up", Up, None),
            KeyBinding::new("f5", Refresh, None),
            KeyBinding::new("ctrl-l", EditAddress, None),
            KeyBinding::new("cmd-l", EditAddress, None),
            // File list (only while the list has focus)
            KeyBinding::new("up", MoveSelectionUp, Some("ContentList")),
            KeyBinding::new("down", MoveSelectionDown, Some("ContentList")),
            KeyBinding::new("enter", OpenSelected, Some("ContentList")),
            KeyBinding::new("backspace", Up, Some("ContentList")),
            // File operations (guarded in the handlers while a text field
            // or a dialog has focus).
            KeyBinding::new("escape", Escape, None),
            // Context-menu key opens the menu for the selected entry.
            KeyBinding::new("menu", OpenContextMenu, None),
            KeyBinding::new("Menu", OpenContextMenu, None),
            KeyBinding::new("ctrl-shift-n", NewFolder, None),
            // Phase 4: view modes, preview pane, dual pane (Windows-like keys).
            KeyBinding::new("ctrl-shift-6", ViewDetails, None),
            KeyBinding::new("ctrl-shift-^", ViewDetails, None),
            KeyBinding::new("ctrl-^", ViewDetails, None),
            KeyBinding::new("ctrl-6", ViewDetails, None),
            KeyBinding::new("ctrl-shift-2", ViewGrid, None),
            KeyBinding::new("ctrl-shift-@", ViewGrid, None),
            KeyBinding::new("ctrl-@", ViewGrid, None),
            KeyBinding::new("ctrl-2", ViewGrid, None),
            KeyBinding::new("alt-p", TogglePreview, None),
            KeyBinding::new("alt-enter", Properties, None),
            // The Linux platform maps the comma keysym to "," (the glyph),
            // so the binding must use the character, not the keysym name.
            KeyBinding::new("ctrl-,", SettingsUi, None),
            KeyBinding::new("ctrl-e", ExtractAll, None),
            KeyBinding::new("ctrl-shift-d", ToggleSplit, None),
            KeyBinding::new("f2", Rename, None),
            KeyBinding::new("delete", Delete, None),
            KeyBinding::new("shift-delete", PermanentDelete, None),
            KeyBinding::new("cmd-c", Copy, None),
            KeyBinding::new("ctrl-c", Copy, None),
            KeyBinding::new("cmd-x", Cut, None),
            KeyBinding::new("ctrl-x", Cut, None),
            KeyBinding::new("cmd-v", Paste, None),
            KeyBinding::new("ctrl-v", Paste, None),
        ];
        bindings.extend(text_input::key_bindings());
        cx.bind_keys(bindings);
    }

    // ---------------------------------------------------------------- theme

    pub fn theme(&self) -> Theme {
        Theme::new(self.state.settings.theme_mode, self.state.settings.accent_index)
    }

    /// Push the current theme's colors into the text fields.
    fn sync_input_colors(&self, cx: &mut Context<Self>) {
        let theme = self.theme();
        for input in [&self.address_input, &self.search_input, &self.dialog_input] {
            input.update(cx, |input, _| {
                input.accent = theme.accent;
                input.placeholder_color = theme.text_muted;
            });
        }
    }

    /// Write settings + recent + favorites to the config file. Cheap
    /// (a few KB) — called after every preference change.
    fn persist(&self) {
        let mut cfg = self.state.cfg.clone();
        self.state.settings.apply_to(&mut cfg);
        if let Err(err) = config::save(&config::default_path(), &cfg) {
            log::warn!("cannot save config: {err}");
        }
    }

    pub fn cycle_theme(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.state.settings.theme_mode = self.state.settings.theme_mode.next();
        self.sync_input_colors(cx);
        self.state.status_text = format!("Theme: {}", self.state.settings.theme_mode.label());
        self.persist();
        cx.notify();
    }

    pub fn set_accent(&mut self, index: usize, _: &mut Window, cx: &mut Context<Self>) {
        self.state.settings.accent_index = index;
        self.sync_input_colors(cx);
        self.persist();
        cx.notify();
    }

    // -------------------------------------------------------------- sidebar

    pub fn toggle_sidebar(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.state.settings.sidebar_collapsed = !self.state.settings.sidebar_collapsed;
        cx.notify();
    }

    /// Select a sidebar place that has no real folder behind it:
    /// Recent/Favorites open their virtual list (Phase 6), everything
    /// else (This PC, Network, Recycle Bin) stays an honest status.
    pub fn select_place(&mut self, id: String, label: String, window: &mut Window, cx: &mut Context<Self>) {
        let kind = match id.as_str() {
            "recent" => Some(LibraryKind::Recent),
            "favorites" => Some(LibraryKind::Favorites),
            _ => None,
        };
        if let Some(kind) = kind {
            self.state.selected_place = id;
            self.state.begin_library(kind);
            self.state.status_text = format!("{} — {} items", kind.title(), self.state.library.as_ref().map(|l| l.items.len()).unwrap_or(0));
            self.focus_content(window, cx);
            cx.notify();
            return;
        }
        self.state.selected_place = id;
        self.state.status_text = format!("{label} — not available in this build");
        cx.notify();
    }

    pub fn resize_sidebar(&mut self, width: f32, _: &mut Window, cx: &mut Context<Self>) {
        self.state.settings.sidebar_width = width;
        self.state.settings.clamp_sidebar_width();
        self.persist();
        cx.notify();
    }

    // ----------------------------------------------------------------- tabs

    pub fn new_tab(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.state.add_tab();
        self.state.address_editing = false;
        self.load_current(window, cx);
    }

    pub fn close_tab(&mut self, id: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.state.close_tab(id);
        self.state.address_editing = false;
        self.sync_location_fields();
        if matches!(self.state.active_tab().listing, Listing::Idle) {
            self.load_current(window, cx);
        } else {
            self.state.status_text = self.status_for_active_tab();
            window.focus(&self.content_focus, cx);
            cx.notify();
        }
    }

    pub fn activate_tab(&mut self, id: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.state.activate_tab(id);
        self.state.address_editing = false;
        self.sync_location_fields();
        if self.state.active_tab().dirty {
            // A file operation touched this folder while it was hidden —
            // show the real state now that it is visible.
            self.state.active_tab_mut().dirty = false;
            self.load_current(window, cx);
            return;
        }
        self.state.status_text = self.status_for_active_tab();
        self.refresh_preview(cx);
        window.focus(&self.content_focus, cx);
        cx.notify();
    }

    pub fn hover_tab(&mut self, id: Option<usize>, _: &mut Window, cx: &mut Context<Self>) {
        if self.state.hovered_tab_id != id {
            self.state.hovered_tab_id = id;
            cx.notify();
        }
    }

    // ----------------------------------------------------------- navigation

    /// Current status line derived from the active tab's listing state.
    fn status_for_active_tab(&self) -> String {
        if let Some(archive) = &self.state.archive {
            return format!(
                "{} — {} items",
                archive.breadcrumb(),
                archive.visible.len()
            );
        }
        if let Some(lib) = &self.state.library {
            return format!("{} — {} items", lib.kind.title(), lib.items.len());
        }
        if self.state.search.active {
            let s = &self.state.search;
            if s.loading {
                return "Searching…".to_string();
            }
            if s.results.is_empty() {
                return format!("No matches for '{}'", s.query);
            }
            return if s.total > s.results.len() {
                format!(
                    "{}+ results for '{}' (showing top {})",
                    s.total,
                    s.query,
                    s.results.len()
                )
            } else {
                format!(
                    "{} result{} for '{}'",
                    s.results.len(),
                    if s.results.len() == 1 { "" } else { "s" },
                    s.query
                )
            };
        }
        match &self.state.active_tab().listing {
            Listing::Idle => "Ready".to_string(),
            Listing::Loading => "Loading…".to_string(),
            Listing::Ready => format!("{} items", self.state.active_tab().entries.len()),
            Listing::Error(msg) => msg.clone(),
        }
    }

    /// Mirror the active tab's path into the app-level address/sidebar fields.
    fn sync_location_fields(&mut self) {
        let path = self.state.active_tab().current_path().to_path_buf();
        self.state.current_path = path.to_string_lossy().into_owned();
        match sidebar::place_for_path(&path) {
            Some((id, label)) => {
                self.state.selected_place = id;
                self.state.current_place_label = label;
            }
            None => {
                self.state.selected_place = String::new();
                self.state.current_place_label = filesystem::title_for_path(&path);
            }
        }
    }

    fn focus_content(&self, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.content_focus, cx);
    }

    /// Navigate the active tab to `path`. `push_history` adds a history
    /// entry (sidebar/breadcrumbs/double-click); back/forward/up mutate the
    /// history themselves and call `load_current` instead.
    pub fn navigate_to(&mut self, path: PathBuf, push_history: bool, window: &mut Window, cx: &mut Context<Self>) {
        // Validate before touching any state so a bad path keeps the current
        // view (and the address edit) intact.
        match std::fs::metadata(&path) {
            Ok(meta) if meta.is_dir() => {}
            Ok(_) => {
                self.state.status_text = format!("Not a folder: {}", path.display());
                cx.notify();
                return;
            }
            Err(err) => {
                self.state.status_text = format!("Cannot open {}: {err}", path.display());
                cx.notify();
                return;
            }
        }
        let path = normalize_path(path);
        let load_id = self.state.next_load_id();
        {
            let tab = self.state.active_tab_mut();
            if push_history {
                tab.history.push(path);
            }
            tab.title = filesystem::title_for_path(tab.current_path());
            tab.pending_selection = None;
            tab.begin_load(load_id);
        }
        self.state.address_editing = false;
        self.state.last_entry_click = None;
        self.sync_location_fields();
        self.state.status_text = format!(
            "Loading {}…",
            filesystem::title_for_path(self.state.active_tab().current_path())
        );
        self.focus_content(window, cx);
        let pane = self.state.active_pane;
        self.spawn_listing(pane, cx);
        cx.notify();
    }

    /// Reload whatever path the active tab's history currently points at.
    fn load_current(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.start_active_load(cx);
        self.focus_content(window, cx);
    }

    /// Begin loading the active tab's current path without moving focus
    /// (used for refreshes after file operations too).
    fn start_active_load(&mut self, cx: &mut Context<Self>) {
        let pane = self.state.active_pane;
        self.start_pane_load(pane, cx);
    }

    /// Begin loading `pane`'s active tab. Address/status fields only change
    /// when the loaded pane is the active one (the second pane loads silently).
    fn start_pane_load(&mut self, pane: usize, cx: &mut Context<Self>) {
        let load_id = self.state.next_load_id();
        {
            let tab = self.state.panes[pane].tab_mut();
            tab.title = filesystem::title_for_path(tab.current_path());
            tab.begin_load(load_id);
        }
        if pane == self.state.active_pane {
            self.state.address_editing = false;
            self.state.last_entry_click = None;
            self.sync_location_fields();
            self.state.status_text = format!(
                "Loading {}…",
                filesystem::title_for_path(self.state.active_tab().current_path())
            );
        }
        self.spawn_listing(pane, cx);
        cx.notify();
    }

    /// Read the directory on a background thread, then stream the sorted
    /// entries onto the list in chunks so huge folders never block the UI.
    /// Stale results (older generation) are dropped.
    fn spawn_listing(&mut self, pane: usize, cx: &mut Context<Self>) {
        let path = self.state.panes[pane].tab().current_path().to_path_buf();
        let (key, order) = self.state.panes[pane].tab().sort;
        let load_id = self.state.panes[pane].tab().generation;
        cx.spawn(async move |this, cx| {
            let read = cx
                .background_executor()
                .spawn(async move { filesystem::list_dir(&path) })
                .await;
            let mut pending = match read {
                Ok(mut entries) => {
                    filesystem::sort_entries(&mut entries, key, order);
                    entries
                }
                Err(err) => {
                    this.update(cx, |this, cx| this.apply_load_error(load_id, err.to_string(), cx))
                        .ok();
                    return;
                }
            };
            let total = pending.len();
            let mut first = true;
            loop {
                let take = pending.len().min(LIST_CHUNK);
                let batch: Vec<EntryMeta> = pending.drain(..take).collect();
                let done = pending.is_empty();
                let alive = this
                    .update(cx, |this, cx| this.apply_chunk(load_id, batch, first, done, total, cx))
                    .unwrap_or(false);
                if !alive {
                    return; // superseded by a newer navigation
                }
                first = false;
                if done {
                    return;
                }
                cx.background_executor().timer(CHUNK_PACE).await;
            }
        })
        .detach();
    }

    /// Apply one batch of entries. Returns false when `load_id` is stale.
    fn apply_chunk(
        &mut self,
        load_id: u64,
        batch: Vec<EntryMeta>,
        first: bool,
        done: bool,
        _total: usize,
        cx: &mut Context<Self>,
    ) -> bool {
        let status;
        let mut batch = batch;
        if !self.state.settings.show_hidden {
            batch.retain(|e| !e.name.starts_with('.'));
        }
        {
            // Locate the tab this load belongs to — it may no longer be the
            // active one if the user switched tabs mid-load.
            let Some(tab) = self.state.find_tab_mut(load_id) else {
                return false;
            };
            if first {
                tab.listing = Listing::Ready;
            }
            tab.entries.extend(batch);
            if done {
                tab.listing = Listing::Ready;
                if let Some(name) = tab.pending_selection.take() {
                    tab.selected = tab.entries.iter().position(|e| e.name == name);
                }
                status = format!("{} items", tab.entries.len());
            } else {
                return true;
            }
        }
        if self.state.active_tab().generation == load_id {
            self.state.status_text = status;
            self.refresh_preview(cx);
        }
        cx.notify();
        true
    }

    fn apply_load_error(&mut self, load_id: u64, err: String, cx: &mut Context<Self>) {
        let Some(tab) = self.state.find_tab_mut(load_id) else {
            return;
        };
        tab.listing = Listing::Error(err.clone());
        if self.state.active_tab().generation == load_id {
            self.state.status_text = format!("Cannot read folder: {err}");
        }
        cx.notify();
    }

    // ------------------------------------------------------- list behaviour

    /// Column header click: toggle or activate a sort key.
    pub fn set_sort(&mut self, pane: usize, key: SortKey, window: &mut Window, cx: &mut Context<Self>) {
        self.state.set_active_pane(pane);
        let selected_path;
        {
            let tab = self.state.active_tab_mut();
            if tab.sort.0 == key {
                tab.sort.1 = tab.sort.1.toggled();
            } else {
                tab.sort.0 = key;
                tab.sort.1 = key.default_order();
            }
            let (k, o) = tab.sort;
            selected_path = tab
                .selected
                .and_then(|i| tab.entries.get(i).map(|e| e.path.clone()));
            filesystem::sort_entries(&mut tab.entries, k, o);
            tab.selected = selected_path.and_then(|p| tab.entries.iter().position(|e| e.path == p));
            self.state.status_text = format!("Sorted by {} {}", key.label(), tab.sort.1.arrow());
        }
        if let Some(i) = self.state.active_tab().selected {
            self.content_scroll[pane]
                .scroll_to_item(i, ScrollStrategy::Nearest);
        }
        self.focus_content(window, cx);
        cx.notify();
    }

    /// Row click: select; a second click on the same row within the
    /// double-click window opens it (GPUI does not count clicks itself).
    pub fn on_entry_click(
        &mut self,
        pane: usize,
        index: usize,
        event: &ClickEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !matches!(
            event,
            ClickEvent::Mouse(click) if click.down.button == gpui::MouseButton::Left
        ) {
            return;
        }
        // Clicking a row also makes its pane the active one (dual-pane).
        self.state.set_active_pane(pane);
        self.focus_content(window, cx);
        let tab = self.state.active_tab_mut();
        if index >= tab.entries.len() {
            return;
        }
        tab.selected = Some(index);
        let is_double = match self.state.last_entry_click {
            Some((p, i, at)) if p == pane && i == index && at.elapsed() < DOUBLE_CLICK => true,
            _ => false,
        };
        self.state.last_entry_click = if is_double {
            None
        } else {
            Some((pane, index, Instant::now()))
        };
        if is_double {
            let entry = self.state.active_tab().entries.get(index).cloned();
            if let Some(entry) = entry {
                self.open_entry(&entry, window, cx);
                return;
            }
        }
        self.refresh_preview(cx);
        cx.notify();
    }

    /// Open the selected entry (Enter key) — folders navigate, files launch.
    pub(crate) fn action_open_entry(&mut self, _: &OpenSelected, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(lib) = &self.state.library {
            let entry = lib.selection.and_then(|i| lib.items.get(i)).cloned();
            if let Some(entry) = entry {
                self.state.reset_library();
                self.state.status_text = self.status_for_active_tab();
                self.open_path(entry.path, window, cx);
            }
            return;
        }
        if let Some(archive) = &self.state.archive {
            let entry = archive.selection.and_then(|i| archive.visible.get(i)).cloned();
            if let Some(entry) = entry {
                self.open_archive_entry(entry, window, cx);
            }
            return;
        }
        if self.state.search.active {
            let entry = self
                .state
                .search
                .selection
                .and_then(|i| self.state.search.results.get(i))
                .cloned();
            if let Some(entry) = entry {
                self.open_search_entry(entry, window, cx);
            }
            return;
        }
        let entry = self
            .state
            .active_tab()
            .selected
            .and_then(|i| self.state.active_tab().entries.get(i).cloned());
        if let Some(entry) = entry {
            self.open_entry(&entry, window, cx);
        }
    }

    fn open_entry(&mut self, entry: &EntryMeta, window: &mut Window, cx: &mut Context<Self>) {
        self.open_path(entry.path.clone(), window, cx);
    }

    /// Open any path: folders navigate into them, files launch with the
    /// OS default application (used by double-click, Enter and the menu).
    pub fn open_path(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        match std::fs::metadata(&path) {
            Ok(meta) if meta.is_dir() => {
                self.navigate_to(path, true, window, cx);
            }
            Ok(_) => {
                // Resolve our own Shell Links to their target first.
                if path.extension().is_some_and(|e| e.eq_ignore_ascii_case("lnk"))
                    && let Ok(bytes) = std::fs::read(&path)
                    && let Some(target) = shortcuts::parse_target(&bytes)
                    && target != path
                {
                    self.state.status_text =
                        format!("Shortcut → {}", target.display());
                    cx.notify();
                    self.open_path(target, window, cx);
                    return;
                }
                // ZIP archives open in the built-in browser.
                if archive::is_archive(&path) {
                    match self.state.open_archive(path.clone()) {
                        Ok(()) => {
                            self.state.status_text = format!(
                                "Opened archive — {} members",
                                self.state.archive.as_ref().map(|a| a.members.len()).unwrap_or(0)
                            );
                            self.focus_content(window, cx);
                            cx.notify();
                        }
                        Err(err) => {
                            self.state.status_text =
                                format!("Cannot open archive: {err}");
                            cx.notify();
                        }
                    }
                    return;
                }
                let name = path
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_else(|| path.display().to_string());
                self.state.status_text = format!("Opening {name}…");
                cx.notify();
                match filesystem::open_with_default(&path) {
                    Ok(()) => {
                        // Remember successful opens for the Recent view.
                        self.state.record_recent(&path);
                        self.persist();
                        cx.notify();
                    }
                    Err(err) => {
                        self.state.status_text = format!("Cannot open {name}: {err}");
                        cx.notify();
                    }
                }
            }
            Err(err) => {
                self.state.status_text = format!("Cannot open {}: {err}", path.display());
                cx.notify();
            }
        }
    }

    pub(crate) fn action_move_selection_up(&mut self, _: &MoveSelectionUp, window: &mut Window, cx: &mut Context<Self>) {
        self.move_selection(-1, window, cx);
    }

    pub(crate) fn action_move_selection_down(&mut self, _: &MoveSelectionDown, window: &mut Window, cx: &mut Context<Self>) {
        self.move_selection(1, window, cx);
    }

    fn move_selection(&mut self, delta: i64, window: &mut Window, cx: &mut Context<Self>) {
        if self.state.search.active {
            let count = self.state.search.results.len();
            if count == 0 {
                return;
            }
            let next = match self.state.search.selection {
                Some(i) => (i as i64 + delta).clamp(0, count as i64 - 1) as usize,
                None if delta > 0 => 0,
                None => count - 1,
            };
            self.state.search.selection = Some(next);
            self.state.search.last_click = None;
            self.content_scroll[self.state.active_pane]
                .scroll_to_item(next, ScrollStrategy::Nearest);
            self.focus_content(window, cx);
            cx.notify();
            return;
        }
        if let Some(lib) = &mut self.state.library {
            let count = lib.items.len();
            if count == 0 {
                return;
            }
            let next = match lib.selection {
                Some(i) => (i as i64 + delta).clamp(0, count as i64 - 1) as usize,
                None if delta > 0 => 0,
                None => count - 1,
            };
            lib.selection = Some(next);
            lib.last_click = None;
            self.content_scroll[self.state.active_pane]
                .scroll_to_item(next, ScrollStrategy::Nearest);
            self.focus_content(window, cx);
            cx.notify();
            return;
        }
        if let Some(archive) = &mut self.state.archive {
            let count = archive.visible.len();
            if count == 0 {
                return;
            }
            let next = match archive.selection {
                Some(i) => (i as i64 + delta).clamp(0, count as i64 - 1) as usize,
                None if delta > 0 => 0,
                None => count - 1,
            };
            archive.selection = Some(next);
            archive.last_click = None;
            self.content_scroll[self.state.active_pane]
                .scroll_to_item(next, ScrollStrategy::Nearest);
            self.focus_content(window, cx);
            cx.notify();
            return;
        }
        let pane = self.state.active_pane;
        let tab = self.state.active_tab_mut();
        let count = tab.entries.len();
        if count == 0 {
            return;
        }
        let next = match tab.selected {
            Some(i) => (i as i64 + delta).clamp(0, count as i64 - 1) as usize,
            None if delta > 0 => 0,
            None => count - 1,
        };
        tab.selected = Some(next);
        self.state.last_entry_click = None;
        self.content_scroll[pane].scroll_to_item(next, ScrollStrategy::Nearest);
        self.focus_content(window, cx);
        self.refresh_preview(cx);
        cx.notify();
    }

    // -------------------------------------------------- phase 6: archive

    /// Open the selected archive entry: folders descend, files are
    /// extracted to a temp folder and launched (the archive itself is
    /// never modified).
    fn open_archive_entry(
        &mut self,
        entry: crate::archive::ArchiveEntry,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if entry.is_dir {
            if let Some(archive) = &mut self.state.archive {
                archive.descend(&entry.name);
                self.state.status_text = self.status_for_active_tab();
                self.content_scroll[self.state.active_pane]
                    .scroll_to_item(0, ScrollStrategy::Nearest);
                self.focus_content(window, cx);
                cx.notify();
            }
            return;
        }
        let (archive_path, member) = match &self.state.archive {
            Some(a) => (a.archive_path.clone(), entry.path.clone()),
            None => return,
        };
        match archive::extract_member_to_temp(&archive_path, &member) {
            Ok(temp) => match filesystem::open_with_default(&temp) {
                Ok(()) => {
                    self.state.status_text =
                        format!("Opened {} from archive", entry.name);
                }
                Err(err) => {
                    self.state.status_text =
                        format!("Cannot open {}: {err}", entry.name);
                }
            },
            Err(err) => {
                self.state.status_text = format!("Cannot extract {}: {err}", entry.name);
            }
        }
        self.focus_content(window, cx);
        cx.notify();
    }

    /// Single/double click on an archive row.
    pub fn on_archive_click(
        &mut self,
        row: usize,
        event: &ClickEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let left = matches!(
            event,
            ClickEvent::Mouse(click) if click.down.button == gpui::MouseButton::Left
        );
        if !left || self.state.archive.as_ref().map(|a| a.visible.len()).unwrap_or(0) <= row {
            return;
        }
        let double = matches!(
            self.state.archive.as_ref().and_then(|a| a.last_click),
            Some((i, at)) if i == row && at.elapsed() < DOUBLE_CLICK
        );
        if let Some(archive) = &mut self.state.archive {
            archive.last_click = Some((row, Instant::now()));
            archive.selection = Some(row);
        }
        if double {
            let entry = self
                .state
                .archive
                .as_ref()
                .and_then(|a| a.visible.get(row))
                .cloned();
            if let Some(entry) = entry {
                self.open_archive_entry(entry, window, cx);
            }
        } else {
            self.focus_content(window, cx);
            cx.notify();
        }
    }

    /// Ctrl+E / background menu: extract the open archive to a folder.
    pub fn action_extract_all(&mut self, _: &ExtractAll, window: &mut Window, cx: &mut Context<Self>) {
        if self.state.archive.is_some() {
            self.begin_extract_dialog(window, cx);
        }
    }

    pub fn menu_extract_all(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.close_menu(cx);
        if self.state.archive.is_some() {
            self.begin_extract_dialog(window, cx);
        }
    }

    fn begin_extract_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(archive) = &self.state.archive else {
            return;
        };
        let dest = archive
            .archive_path
            .parent()
            .map(|p| p.display().to_string())
            .unwrap_or_else(|| ".".to_string());
        let kind = DialogKind::Extract {
            archive: archive.archive_path.clone(),
        };
        self.begin_dialog(kind, "Destination folder", &dest, window, cx);
    }

    /// Extract every member of the archive to the chosen destination
    /// (background thread; existing files are never overwritten).
    fn confirm_extract(&mut self, archive_path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        let raw = self.dialog_input.read(cx).content.to_string();
        let dest = filesystem::parse_path(
            raw.trim(),
            &PathBuf::from(&self.state.current_path),
        );
        self.state.dialog = None;
        self.state.op_progress = Some(OpProgress {
            done: 0,
            total: 1,
            label: "Extracting".to_string(),
        });
        self.focus_content(window, cx);
        cx.notify();
        let dest_for_refresh = dest.clone();
        cx.spawn(async move |this, cx| {
            let report = cx
                .background_executor()
                .spawn(async move { archive::extract_zip(&archive_path, &[], &dest) })
                .await;
            this.update(cx, |this, cx| {
                this.state.op_progress = None;
                match report {
                    Ok(r) => {
                        let mut msg = format!(
                            "Extracted {} item{}",
                            r.extracted,
                            if r.extracted == 1 { "" } else { "s" }
                        );
                        if r.skipped > 0 {
                            msg.push_str(&format!(" ({} existing skipped)", r.skipped));
                        }
                        if r.failed > 0 {
                            msg.push_str(&format!(" ({} failed)", r.failed));
                        }
                        this.state.status_text = msg;
                        this.refresh_touched(&[dest_for_refresh.clone()], cx);
                    }
                    Err(err) => {
                        this.state.status_text = format!("Extract failed: {err}");
                        cx.notify();
                    }
                }
            })
            .ok();
        })
        .detach();
    }

    // ------------------------------------------------  phase 6: properties

    /// Alt+Enter (or the context menu): show properties for the
    /// selection — menu target first, then search/library/tab selection.
    pub fn action_properties(&mut self, _: &Properties, window: &mut Window, cx: &mut Context<Self>) {
        let Some(path) = self.action_paths().into_iter().next() else {
            self.state.status_text = "Select an item first".to_string();
            cx.notify();
            return;
        };
        self.open_properties(path, window, cx);
    }

    /// Open the Properties dialog: stats are synchronous; a folder's
    /// recursive size streams in afterwards (generation-guarded).
    pub fn open_properties(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        let info = properties::describe(&path);
        let measuring = info.is_dir;
        let generation = properties::next_generation();
        self.state.menu = None;
        self.state.properties = Some(PropertiesState {
            info: info.clone(),
            measuring,
            generation,
        });
        self.state.dialog = Some(DialogKind::Properties { path: path.clone() });
        self.focus_content(window, cx);
        cx.notify();
        if measuring {
            cx.spawn(async move |this, cx| {
                let measured = cx
                    .background_executor()
                    .spawn(async move { properties::measure_dir(&path) })
                    .await;
                this.update(cx, |this, cx| {
                    if let Some(ps) = &mut this.state.properties
                        && ps.generation == generation
                    {
                        ps.info.size = measured.bytes;
                        ps.info.child_files = measured.files;
                        ps.info.child_dirs = measured.dirs;
                        ps.info.measure_complete = measured.complete;
                        ps.measuring = false;
                        cx.notify();
                    }
                })
                .ok();
            })
            .detach();
        }
    }

    // --------------------------------------------- phase 6: settings UI

    /// Ctrl+, — open the Settings dialog.
    pub fn action_settings_ui(&mut self, _: &SettingsUi, window: &mut Window, cx: &mut Context<Self>) {
        self.state.menu = None;
        self.state.dialog = Some(DialogKind::Settings);
        self.focus_content(window, cx);
        cx.notify();
    }

    /// Settings row: cycle the theme (same as the toolbar button).
    pub fn settings_cycle_theme(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.cycle_theme(window, cx);
    }

    /// Settings row: toggle dotfiles; listings and search re-run so the
    /// change is visible immediately.
    pub fn settings_toggle_hidden(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.state.settings.show_hidden = !self.state.settings.show_hidden;
        self.persist();
        // Reload visible listings so the filter applies right away.
        for pane in 0..2 {
            let loaded = matches!(
                self.state.panes[pane].tab().listing,
                Listing::Ready | Listing::Idle
            );
            if loaded && (pane == 0 || self.state.split) {
                self.start_pane_load(pane, cx);
            }
        }
        if self.state.search.active {
            self.run_search(cx);
        }
        cx.notify();
    }

    /// Settings row: cycle the accent color through the palette.
    pub fn settings_cycle_accent(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        let count = crate::ui::theme::ACCENTS.len();
        self.state.settings.accent_index = (self.state.settings.accent_index + 1) % count.max(1);
        self.sync_input_colors(cx);
        self.persist();
        cx.notify();
    }

    /// Settings row: reset the sidebar width to the default.
    pub fn settings_reset_sidebar(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.state.settings.sidebar_width = Settings::SIDEBAR_DEFAULT_WIDTH;
        self.persist();
        cx.notify();
    }

    // ------------------------------------------- phase 6: shortcuts/menu

    /// Ctrl+? no — context menu / action: create a .lnk next to the
    /// selected item (Windows naming rules, works on any platform).
    pub fn action_create_shortcut(&mut self, _: &CreateShortcut, window: &mut Window, cx: &mut Context<Self>) {
        let Some(target) = self.action_paths().into_iter().next() else {
            self.state.status_text = "Select an item first".to_string();
            cx.notify();
            return;
        };
        let dest = target
            .parent()
            .map(|p| p.to_path_buf())
            .unwrap_or_else(|| PathBuf::from(&self.state.current_path));
        match shortcuts::create_shortcut(&target, &dest) {
            Ok(created) => {
                let name = created
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default();
                self.state.status_text = format!("Created {name}");
                self.refresh_touched(&[dest], cx);
                let _ = window;
            }
            Err(err) => {
                self.state.status_text = format!("Cannot create shortcut: {err}");
                cx.notify();
            }
        }
    }

    // ------------------------------------------ phase 6: menu handlers

    pub fn menu_properties(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        self.close_menu(cx);
        self.open_properties(path, window, cx);
    }

    pub fn menu_create_shortcut(&mut self, path: PathBuf, _: &mut Window, cx: &mut Context<Self>) {
        self.close_menu(cx);
        let dest = path
            .parent()
            .map(|p| p.to_path_buf())
            .unwrap_or_else(|| PathBuf::from(&self.state.current_path));
        match shortcuts::create_shortcut(&path, &dest) {
            Ok(created) => {
                let name = created
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default();
                self.state.status_text = format!("Created {name}");
                self.refresh_touched(&[dest], cx);
            }
            Err(err) => {
                self.state.status_text = format!("Cannot create shortcut: {err}");
                cx.notify();
            }
        }
    }

    pub fn menu_toggle_favorite(&mut self, path: PathBuf, _: &mut Window, cx: &mut Context<Self>) {
        self.close_menu(cx);
        let added = self.state.toggle_favorite(&path);
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| path.display().to_string());
        self.state.status_text = if added {
            format!("Added {name} to favorites")
        } else {
            format!("Removed {name} from favorites")
        };
        self.persist();
        cx.notify();
    }

    // -------------------------------------------------- phase 5: search

    /// Build the background filename index (idempotent; the first search
    /// also triggers it). Runs on a background executor so the window
    /// never blocks, even on a huge tree.
    pub fn start_index_build(&mut self, cx: &mut Context<Self>) {
        if matches!(
            self.state.index_status,
            IndexStatus::Building | IndexStatus::Ready
        ) {
            return;
        }
        self.state.index_status = IndexStatus::Building;
        let roots = vec![filesystem::home_dir()];
        cx.spawn(async move |this, cx| {
            let index = cx
                .background_executor()
                .spawn(async move { FileIndex::build(&roots) })
                .await;
            this.update(cx, |this, cx| {
                this.state.index = Arc::new(index);
                this.state.index_status = IndexStatus::Ready;
                // Directories touched while the walk was running.
                let dirty = std::mem::take(&mut this.state.index_dirty);
                if !dirty.is_empty() {
                    let idx = Arc::make_mut(&mut this.state.index);
                    for dir in dirty {
                        idx.reindex_dir(&dir);
                    }
                }
                // A search was waiting for the index.
                if this.state.search.active && this.state.search.loading {
                    this.run_search(cx);
                } else {
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    /// Execute the armed query on a background thread; results are applied
    /// only if the generation is still current.
    fn run_search(&mut self, cx: &mut Context<Self>) {
        if !self.state.search.active {
            return;
        }
        let mut query = search::Query::parse(&self.state.search.query);
        query.include_hidden = self.state.settings.show_hidden;
        let generation = self.state.search.generation;
        let index = self.state.index.clone();
        cx.spawn(async move |this, cx| {
            let outcome = cx
                .background_executor()
                .spawn(async move { search::search(&index, &query) })
                .await;
            this.update(cx, |this, cx| {
                if this.state.apply_search(generation, outcome.results, outcome.total) {
                    this.state.status_text = this.status_for_active_tab();
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    /// Enter pressed in the search field: arm the results view and run.
    pub fn submit_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let query = self.search_input.read(cx).content.to_string();
        let query = query.trim().to_string();
        if query.is_empty() {
            if self.state.search.active {
                self.clear_search(window, cx);
            }
            return;
        }
        self.state.begin_search(query);
        self.state.status_text = "Searching…".to_string();
        match self.state.index_status {
            IndexStatus::Ready => self.run_search(cx),
            // The pending search runs when the index finishes building.
            IndexStatus::Building => cx.notify(),
            IndexStatus::NotStarted | IndexStatus::Failed(_) => {
                self.start_index_build(cx);
            }
        }
        // Focus the results so arrows/Enter drive them immediately.
        self.focus_content(window, cx);
        cx.notify();
    }

    /// Leave the results view, clear the field and restore folder status.
    pub fn clear_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.state.reset_search();
        self.search_input.update(cx, |input, cx| {
            input.set_content("", cx);
        });
        self.state.status_text = self.status_for_active_tab();
        self.focus_content(window, cx);
        cx.notify();
    }

    /// File operations touched these folders — schedule an index refresh.
    fn mark_index_dirty(&mut self, dirs: &[PathBuf], cx: &mut Context<Self>) {
        if matches!(self.state.index_status, IndexStatus::NotStarted) {
            return;
        }
        for dir in dirs {
            if !self.state.index_dirty.contains(dir) {
                self.state.index_dirty.push(dir.clone());
            }
        }
        if self.state.index_status == IndexStatus::Ready {
            self.reindex_dirty(cx);
        }
    }

    /// Re-scan the dirty directories on a background thread. The snapshot
    /// Arc is cloned (cheap) and deep-copied only on the background thread
    /// via `Arc::make_mut`, so the UI thread never pays for the refresh.
    fn reindex_dirty(&mut self, cx: &mut Context<Self>) {
        if self.state.index_dirty.is_empty()
            || self.state.index_refreshing
            || self.state.index_status != IndexStatus::Ready
        {
            return;
        }
        self.state.index_refreshing = true;
        let dirty = std::mem::take(&mut self.state.index_dirty);
        let mut index = self.state.index.clone();
        let rerun_search = self.state.search.active && !self.state.search.loading;
        cx.spawn(async move |this, cx| {
            let index = cx
                .background_executor()
                .spawn(async move {
                    let idx = Arc::make_mut(&mut index);
                    for dir in &dirty {
                        idx.reindex_dir(dir);
                    }
                    index
                })
                .await;
            this.update(cx, |this, cx| {
                this.state.index = index;
                this.state.index_refreshing = false;
                if !this.state.index_dirty.is_empty() {
                    this.reindex_dirty(cx);
                }
                if rerun_search {
                    this.run_search(cx);
                } else {
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    /// Single/double click on a search result row.
    pub fn on_search_click(
        &mut self,
        row: usize,
        event: &ClickEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let left = matches!(
            event,
            ClickEvent::Mouse(click) if click.down.button == gpui::MouseButton::Left
        );
        if !left || row >= self.state.search.results.len() {
            return;
        }
        let double = matches!(
            self.state.search.last_click,
            Some((i, at)) if i == row && at.elapsed() < DOUBLE_CLICK
        );
        self.state.search.last_click = Some((row, Instant::now()));
        self.state.search.selection = Some(row);
        if double {
            self.state.search.last_click = None;
            let entry = self.state.search.results[row].clone();
            self.open_search_entry(entry, window, cx);
        } else {
            self.focus_content(window, cx);
            cx.notify();
        }
    }

    /// Single/double click on a Recent/Favorites row.
    pub fn on_library_click(
        &mut self,
        row: usize,
        event: &ClickEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let left = matches!(
            event,
            ClickEvent::Mouse(click) if click.down.button == gpui::MouseButton::Left
        );
        if !left || self.state.library.as_ref().map(|l| l.items.len()).unwrap_or(0) <= row {
            return;
        }
        let double = matches!(
            self.state.library.as_ref().and_then(|l| l.last_click),
            Some((i, at)) if i == row && at.elapsed() < DOUBLE_CLICK
        );
        if let Some(lib) = &mut self.state.library {
            lib.last_click = Some((row, Instant::now()));
            lib.selection = Some(row);
        }
        if double {
            let entry = self
                .state
                .library
                .as_ref()
                .and_then(|l| l.items.get(row))
                .cloned();
            if let Some(entry) = entry {
                self.state.reset_library();
                self.state.status_text = self.status_for_active_tab();
                self.open_path(entry.path, window, cx);
            }
        } else {
            self.focus_content(window, cx);
            cx.notify();
        }
    }

    /// Open a search result: folders navigate into them, files launch with
    /// the OS default application (the results view closes first).
    fn open_search_entry(&mut self, entry: EntryMeta, window: &mut Window, cx: &mut Context<Self>) {
        self.clear_search(window, cx);
        if entry.is_dir {
            self.navigate_to(entry.path, true, window, cx);
        } else {
            self.open_path(entry.path, window, cx);
        }
    }

    // ------------------------------------------------------------- address

    /// Ctrl+L / edit button: show the text field with the current path.
    pub fn action_edit_address(&mut self, _: &EditAddress, window: &mut Window, cx: &mut Context<Self>) {
        self.begin_address_edit(window, cx);
    }

    /// Toggle button in the address bar: enter or leave edit mode.
    pub fn toggle_address_edit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.state.address_editing {
            self.state.address_editing = false;
            self.focus_content(window, cx);
            cx.notify();
        } else {
            self.begin_address_edit(window, cx);
        }
    }

    fn begin_address_edit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.state.dialog.is_some() {
            return;
        }
        self.state.address_editing = true;
        let path = self.state.current_path.clone();
        let focus = self.address_input.read(cx).focus_handle.clone();
        window.focus(&focus, cx);
        self.address_input.update(cx, |input, cx| {
            input.set_content(path, cx);
            input.select_all_now(window, cx);
        });
        cx.notify();
    }

    /// Enter in any text field: navigate if the address bar is focused,
    /// otherwise leave the field (search arrives with Phase 5).
    pub(crate) fn action_submit(&mut self, _: &text_input::Submit, window: &mut Window, cx: &mut Context<Self>) {
        if self.state.dialog.is_some() {
            self.confirm_dialog(window, cx);
            return;
        }
        if self.address_input.read(cx).focus_handle.is_focused(window) {
            let text = self.address_input.read(cx).content.to_string();
            let current = PathBuf::from(&self.state.current_path);
            let target = filesystem::parse_path(&text, &current);
            self.navigate_to(target, true, window, cx);
        } else if self.search_input.read(cx).focus_handle.is_focused(window) {
            self.submit_search(window, cx);
        } else {
            window.blur(cx);
        }
    }

    // ---------------------------------------------------- file operations

    /// True when cut/copy/paste/delete/rename/new-folder may run: no modal
    /// dialog, no address editing, no other operation in flight, and the
    /// keystroke did not land in a text field.
    fn file_actions_allowed(&self, window: &Window, cx: &App) -> bool {
        self.state.dialog.is_none()
            && self.state.op_progress.is_none()
            && !self.state.address_editing
            && !self.address_input.read(cx).focus_handle.is_focused(window)
            && !self.search_input.read(cx).focus_handle.is_focused(window)
            && !self.dialog_input.read(cx).focus_handle.is_focused(window)
    }

    /// Paths the current command acts on: the context-menu entry when a
    /// menu is open, otherwise the selected row.
    fn action_paths(&self) -> Vec<PathBuf> {
        if let Some(menu) = &self.state.menu
            && let MenuTarget::Entry(path) = &menu.target
        {
            return vec![path.clone()];
        }
        // In the results views the selection lives outside the tab, so
        // cut/copy/delete/rename act on the selected result/row.
        if self.state.search.active {
            return self
                .state
                .search
                .selection
                .and_then(|i| self.state.search.results.get(i))
                .map(|e| vec![e.path.clone()])
                .unwrap_or_default();
        }
        if let Some(lib) = &self.state.library {
            return lib
                .selection
                .and_then(|i| lib.items.get(i))
                .map(|e| vec![e.path.clone()])
                .unwrap_or_default();
        }
        // Archive members are not real paths: no cut/copy/delete/rename.
        if self.state.archive.is_some() {
            return Vec::new();
        }
        self.state
            .active_tab()
            .selected
            .and_then(|i| self.state.active_tab().entries.get(i))
            .map(|e| vec![e.path.clone()])
            .unwrap_or_default()
    }

    // ------------------------------------------------------------ clipboard

    pub fn action_cut(&mut self, _: &Cut, window: &mut Window, cx: &mut Context<Self>) {
        if !self.file_actions_allowed(window, cx) {
            return;
        }
        self.set_clipboard(ClipOp::Cut, cx);
    }

    pub fn action_copy(&mut self, _: &Copy, window: &mut Window, cx: &mut Context<Self>) {
        if !self.file_actions_allowed(window, cx) {
            return;
        }
        self.set_clipboard(ClipOp::Copy, cx);
    }

    fn set_clipboard(&mut self, op: ClipOp, cx: &mut Context<Self>) {
        let paths = self.action_paths();
        if paths.is_empty() {
            self.state.status_text = "Select an item first".to_string();
            cx.notify();
            return;
        }
        let verb = match op {
            ClipOp::Cut => "Cut",
            ClipOp::Copy => "Copied",
        };
        let n = paths.len();
        self.state.clipboard = Some(ClipboardEntry { op, paths });
        self.state.status_text = format!("{verb} {n} item{}", if n == 1 { "" } else { "s" });
        cx.notify();
    }

    pub fn action_paste(&mut self, _: &Paste, window: &mut Window, cx: &mut Context<Self>) {
        if !self.file_actions_allowed(window, cx) {
            return;
        }
        self.paste_now(cx);
    }

    /// Plan the paste; ask before writing when destinations exist.
    fn paste_now(&mut self, cx: &mut Context<Self>) {
        let Some(clip) = self.state.clipboard.clone() else {
            self.state.status_text = "Clipboard is empty".to_string();
            cx.notify();
            return;
        };
        let target = self.state.active_tab().current_path().to_path_buf();
        let plan = match operations::build_paste_plan(&clip.paths, &target, clip.op) {
            Ok(plan) => plan,
            Err(err) => {
                self.state.status_text = format!("Cannot paste: {err}");
                cx.notify();
                return;
            }
        };
        if plan.items.is_empty() {
            self.state.status_text = "Nothing to paste".to_string();
            cx.notify();
            return;
        }
        if plan.conflicts.is_empty() {
            let jobs = plan.items.into_iter().map(|item| (item, false)).collect();
            let label = match clip.op {
                ClipOp::Cut => "Moving",
                ClipOp::Copy => "Copying",
            };
            self.execute_plan(jobs, label, cx);
        } else {
            self.state.menu = None;
            self.state.dialog = Some(DialogKind::Conflict {
                items: plan.items,
                conflicts: plan.conflicts,
            });
            cx.notify();
        }
    }

    /// Replace / Skip / Cancel for a paste conflict. Replace is explicit
    /// permission to overwrite — nothing is ever overwritten silently.
    pub fn conflict_choice(&mut self, policy: OverwritePolicy, cx: &mut Context<Self>) {
        let Some(DialogKind::Conflict { items, conflicts }) = self.state.dialog.take() else {
            return;
        };
        if policy == OverwritePolicy::Skip {
            let skipped = conflicts.len();
            if skipped == items.len() {
                self.state.status_text = "Paste skipped (all items conflict)".to_string();
                cx.notify();
                return;
            }
        }
        let jobs: Vec<(PasteItem, bool)> = items
            .into_iter()
            .enumerate()
            .filter_map(|(ix, item)| {
                let conflicting = conflicts.contains(&ix);
                match policy {
                    OverwritePolicy::Replace => Some((item, conflicting)),
                    OverwritePolicy::Skip if !conflicting => Some((item, false)),
                    OverwritePolicy::Skip => None,
                }
            })
            .collect();
        if jobs.is_empty() {
            self.state.status_text = "Paste skipped".to_string();
            cx.notify();
            return;
        }
        self.execute_plan(jobs, "Pasting", cx);
    }

    /// Run a planned paste on background threads, showing live progress in
    /// the status bar, then refresh every folder it touched.
    fn execute_plan(
        &mut self,
        jobs: Vec<(PasteItem, bool)>,
        label: &str,
        cx: &mut Context<Self>,
    ) {
        let total = jobs.len();
        let label = label.to_string();
        let mut touched: Vec<PathBuf> = Vec::new();
        for (item, _) in &jobs {
            let (src, dst) = match item {
                PasteItem::Copy { src, dst } | PasteItem::Move { src, dst } => (src, dst),
            };
            if let Some(parent) = src.parent() {
                touched.push(parent.to_path_buf());
            }
            if let Some(parent) = dst.parent() {
                touched.push(parent.to_path_buf());
            }
        }
        // Explorer selects what was just pasted — remember the first result
        // so the reload re-selects it in the active folder.
        let active_path = self.state.active_tab().current_path().to_path_buf();
        let first_pasted = jobs.first().and_then(|(item, _)| {
            let dst = match item {
                PasteItem::Copy { dst, .. } | PasteItem::Move { dst, .. } => dst,
            };
            (dst.parent() == Some(active_path.as_path()))
                .then(|| dst.file_name().map(|n| n.to_string_lossy().into_owned()))
                .flatten()
        });
        self.state.op_progress = Some(OpProgress {
            done: 0,
            total,
            label: label.clone(),
        });
        cx.notify();

        cx.spawn(async move |this, cx| {
            let mut done = 0usize;
            let mut first_err: Option<String> = None;
            for chunk in jobs.chunks(4) {
                let batch: Vec<(PasteItem, bool)> = chunk.to_vec();
                let count = batch.len();
                let results = cx
                    .background_executor()
                    .spawn(async move {
                        batch
                            .iter()
                            .map(|(item, overwrite)| operations::execute_item(item, *overwrite))
                            .collect::<Vec<_>>()
                    })
                    .await;
                done += count;
                for result in &results {
                    if let Err(err) = result {
                        first_err = Some(err.to_string());
                        break;
                    }
                }
                let _ = this.update(cx, |this, cx| {
                    if let Some(progress) = &mut this.state.op_progress {
                        progress.done = done;
                    }
                    cx.notify();
                });
                if first_err.is_some() {
                    break;
                }
            }
            let _ = this.update(cx, |this, cx| {
                this.state.op_progress = None;
                this.state.status_text = match &first_err {
                    Some(err) => format!("Operation stopped after {done} items: {err}"),
                    None => format!("{label} complete ({done} items)"),
                };
                if let Some(name) = &first_pasted {
                    this.state.active_tab_mut().pending_selection = Some(name.clone());
                }
                this.refresh_touched(&touched, cx);
                cx.notify();
            });
        })
        .detach();
    }

    // --------------------------------------------------------------- delete

    pub fn action_delete(&mut self, _: &Delete, window: &mut Window, cx: &mut Context<Self>) {
        if !self.file_actions_allowed(window, cx) {
            return;
        }
        let paths = self.action_paths();
        if paths.is_empty() {
            self.state.status_text = "Select an item to delete".to_string();
            cx.notify();
            return;
        }
        self.perform_delete(paths, false, cx);
    }

    pub fn action_permanent_delete(
        &mut self,
        _: &PermanentDelete,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.file_actions_allowed(window, cx) {
            return;
        }
        let paths = self.action_paths();
        if paths.is_empty() {
            self.state.status_text = "Select an item to delete".to_string();
            cx.notify();
            return;
        }
        self.state.menu = None;
        self.state.dialog = Some(DialogKind::ConfirmDelete { paths });
        cx.notify();
    }

    /// Shift+Delete confirmation button.
    pub fn delete_confirmed(&mut self, cx: &mut Context<Self>) {
        let Some(DialogKind::ConfirmDelete { paths }) = self.state.dialog.take() else {
            return;
        };
        self.perform_delete(paths, true, cx);
    }

    /// Delete on a background thread: trash (Recycle Bin) by default,
    /// permanent only after explicit confirmation.
    fn perform_delete(&mut self, paths: Vec<PathBuf>, permanent: bool, cx: &mut Context<Self>) {
        let total = paths.len();
        let mut touched: Vec<PathBuf> = Vec::new();
        for path in &paths {
            if let Some(parent) = path.parent() {
                touched.push(parent.to_path_buf());
            }
        }
        let label = if permanent { "Deleting" } else { "Recycling" };
        self.state.op_progress = Some(OpProgress {
            done: 0,
            total,
            label: label.to_string(),
        });
        self.state.menu = None;
        cx.notify();

        cx.spawn(async move |this, cx| {
            let mut done = 0usize;
            let mut first_err: Option<String> = None;
            for chunk in paths.chunks(12) {
                let batch = chunk.to_vec();
                let results = cx
                    .background_executor()
                    .spawn(async move {
                        if permanent {
                            batch
                                .iter()
                                .map(|path| operations::remove_tree(path).map(|_| 1usize))
                                .collect::<Vec<_>>()
                        } else {
                            match operations::trash_paths(&batch) {
                                Ok(n) => vec![Ok(n)],
                                Err(err) => vec![Err(err)],
                            }
                        }
                    })
                    .await;
                for result in &results {
                    match result {
                        Ok(n) => done += n,
                        Err(err) => {
                            first_err = Some(err.to_string());
                            break;
                        }
                    }
                }
                let _ = this.update(cx, |this, cx| {
                    if let Some(progress) = &mut this.state.op_progress {
                        progress.done = done;
                    }
                    cx.notify();
                });
                if first_err.is_some() {
                    break;
                }
            }
            let _ = this.update(cx, |this, cx| {
                this.state.op_progress = None;
                let verb = if permanent {
                    "Deleted"
                } else {
                    "Moved to Recycle Bin"
                };
                this.state.status_text = match &first_err {
                    Some(err) => format!("Delete stopped after {done} items: {err}"),
                    None => format!("{verb}: {done} item{}", if done == 1 { "" } else { "s" }),
                };
                this.refresh_touched(&touched, cx);
                cx.notify();
            });
        })
        .detach();
    }

    // ----------------------------------------------------- rename / create

    pub fn action_rename(&mut self, _: &Rename, window: &mut Window, cx: &mut Context<Self>) {
        if !self.file_actions_allowed(window, cx) {
            return;
        }
        let Some(path) = self.action_paths().into_iter().next() else {
            self.state.status_text = "Select an item to rename".to_string();
            cx.notify();
            return;
        };
        self.begin_rename(path, window, cx);
    }

    fn begin_rename(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        self.begin_dialog(DialogKind::Rename { path }, "Name", &name, window, cx);
    }

    pub fn action_new_folder(&mut self, _: &NewFolder, window: &mut Window, cx: &mut Context<Self>) {
        if !self.file_actions_allowed(window, cx) {
            return;
        }
        self.begin_dialog(DialogKind::NewFolder, "Folder name", "", window, cx);
    }

    fn begin_dialog(
        &mut self,
        kind: DialogKind,
        placeholder: &str,
        initial: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.state.menu = None;
        self.state.dialog = Some(kind);
        self.dialog_input.update(cx, |input, cx| {
            input.placeholder = placeholder.into();
            input.set_content(initial, cx);
        });
        let focus = self.dialog_input.read(cx).focus_handle.clone();
        window.focus(&focus, cx);
        self.dialog_input
            .update(cx, |input, cx| input.select_all_now(window, cx));
        cx.notify();
    }

    /// Enter inside a dialog: confirm input dialogs, cancel the
    /// destructive ones (they require an explicit button click).
    pub fn confirm_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.state.dialog.clone() {
            Some(DialogKind::NewFolder) => self.confirm_new_folder(window, cx),
            Some(DialogKind::Rename { .. }) => self.confirm_rename(window, cx),
            Some(DialogKind::Extract { archive }) => self.confirm_extract(archive, window, cx),
            _ => self.cancel_dialog(window, cx),
        }
    }

    pub fn cancel_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.state.dialog.take().is_some() {
            self.state.properties = None;
            self.state.status_text = self.status_for_active_tab();
            self.focus_content(window, cx);
            cx.notify();
        }
    }

    fn confirm_new_folder(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let raw = self.dialog_input.read(cx).content.to_string();
        let name = match operations::validate_new_name(&raw) {
            Ok(name) => name,
            Err(msg) => {
                self.state.status_text = msg;
                cx.notify();
                return; // dialog stays open for a corrected name
            }
        };
        let target = self.state.active_tab().current_path().to_path_buf();
        let dir = operations::unique_in_dir(&target, &name);
        if let Err(err) = std::fs::create_dir(&dir) {
            self.state.status_text = format!("Cannot create folder: {err}");
            cx.notify();
            return;
        }
        let created = dir
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or(name.clone());
        self.state.dialog = None;
        self.state.status_text = format!("Created {created}");
        self.state.active_tab_mut().pending_selection = Some(created);
        let parent = target.clone();
        self.refresh_touched(&[parent], cx);
        self.focus_content(window, cx);
        cx.notify();
    }

    fn confirm_rename(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(DialogKind::Rename { path }) = self.state.dialog.clone() else {
            return;
        };
        let raw = self.dialog_input.read(cx).content.to_string();
        let name = match operations::validate_new_name(&raw) {
            Ok(name) => name,
            Err(msg) => {
                self.state.status_text = msg;
                cx.notify();
                return;
            }
        };
        let old_name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        if name == old_name {
            self.cancel_dialog(window, cx);
            return;
        }
        let Some(parent) = path.parent().map(|p| p.to_path_buf()) else {
            return;
        };
        let dst = parent.join(&name);
        if dst.exists() {
            self.state.status_text = format!("An item named \"{name}\" already exists");
            cx.notify();
            return;
        }
        if let Err(err) = std::fs::rename(&path, &dst) {
            self.state.status_text = format!("Cannot rename: {err}");
            cx.notify();
            return;
        }
        self.state.dialog = None;
        self.state.status_text = format!("Renamed to {name}");
        self.state.active_tab_mut().pending_selection = Some(name);
        self.refresh_touched(&[parent], cx);
        self.focus_content(window, cx);
        cx.notify();
    }

    // ----------------------------------------------------------- context menu

    /// Right-click on an entry: select it and open the menu at the cursor.
    /// Keyboard invocation of the context menu (Context-Menu/Menu key).
    pub fn action_open_context_menu(
        &mut self,
        _: &OpenContextMenu,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.file_actions_allowed(window, cx) {
            return;
        }
        // Park the menu just inside the list area (window-local coords).
        let (x, y) = (300., 160.);
        let pane = self.state.active_pane;
        if let Some(ix) = self.state.active_tab().selected {
            if let Some(entry) = self.state.active_tab().entries.get(ix).cloned() {
                self.open_entry_menu(pane, entry.path, x, y, window, cx);
                return;
            }
        }
        self.open_background_menu(pane, x, y, cx);
    }

    pub fn open_entry_menu(
        &mut self,
        pane: usize,
        path: PathBuf,
        x: f32,
        y: f32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.state.set_active_pane(pane);
        self.refresh_preview(cx);
        let tab = self.state.active_tab_mut();
        if let Some(ix) = tab.entries.iter().position(|e| e.path == path) {
            tab.selected = Some(ix);
        }
        self.state.last_entry_click = None;
        self.state.menu = Some(MenuState {
            x,
            y,
            target: MenuTarget::Entry(path),
        });
        window.focus(&self.content_focus, cx);
        cx.notify();
    }

    /// Right-click on empty list space.
    pub fn open_background_menu(&mut self, pane: usize, x: f32, y: f32, cx: &mut Context<Self>) {
        self.state.set_active_pane(pane);
        self.state.menu = Some(MenuState {
            x,
            y,
            target: MenuTarget::Background,
        });
        cx.notify();
    }

    /// Right-click on a tab in the strip.
    pub fn open_tab_menu(&mut self, id: usize, x: f32, y: f32, cx: &mut Context<Self>) {
        self.state.menu = Some(MenuState {
            x,
            y,
            target: MenuTarget::Tab(id),
        });
        cx.notify();
    }

    pub fn close_menu(&mut self, cx: &mut Context<Self>) {
        if self.state.menu.take().is_some() {
            cx.notify();
        }
    }

    // Menu item handlers (the shell wires these to clicks).
    pub fn menu_open(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        self.close_menu(cx);
        self.open_path(path, window, cx);
    }

    pub fn menu_cut(&mut self, path: PathBuf, _: &mut Window, cx: &mut Context<Self>) {
        self.close_menu(cx);
        self.set_clipboard_for(vec![path], ClipOp::Cut, cx);
    }

    pub fn menu_copy(&mut self, path: PathBuf, _: &mut Window, cx: &mut Context<Self>) {
        self.close_menu(cx);
        self.set_clipboard_for(vec![path], ClipOp::Copy, cx);
    }

    fn set_clipboard_for(&mut self, paths: Vec<PathBuf>, op: ClipOp, cx: &mut Context<Self>) {
        let verb = match op {
            ClipOp::Cut => "Cut",
            ClipOp::Copy => "Copied",
        };
        let n = paths.len();
        self.state.clipboard = Some(ClipboardEntry { op, paths });
        self.state.status_text = format!("{verb} {n} item{}", if n == 1 { "" } else { "s" });
        cx.notify();
    }

    pub fn menu_paste(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.close_menu(cx);
        self.paste_now(cx);
    }

    pub fn menu_rename(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        self.close_menu(cx);
        self.begin_rename(path, window, cx);
    }

    pub fn menu_delete(&mut self, path: PathBuf, _: &mut Window, cx: &mut Context<Self>) {
        self.close_menu(cx);
        self.perform_delete(vec![path], false, cx);
    }

    pub fn menu_new_folder(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.close_menu(cx);
        self.begin_dialog(DialogKind::NewFolder, "Folder name", "", window, cx);
    }

    // ------------------------------------------------------- phase 4: panes

    /// Make `pane` the active pane (tab strip, address bar, operations).
    pub fn activate_pane(&mut self, pane: usize, window: &mut Window, cx: &mut Context<Self>) {
        if pane == self.state.active_pane {
            self.focus_content(window, cx);
            return;
        }
        self.state.set_active_pane(pane);
        // Leave address edit mode: the field belongs to the previous pane.
        if self.state.address_editing {
            self.state.address_editing = false;
            let path = self.state.current_path.clone();
            self.address_input.update(cx, |input, cx| {
                input.set_content(path, cx);
            });
        }
        self.sync_location_fields();
        self.state.status_text = self.status_for_active_tab();
        self.refresh_preview(cx);
        self.focus_content(window, cx);
        cx.notify();
    }

    /// Ctrl+Shift+D — show or hide the right-hand pane.
    pub fn toggle_split(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.state.set_split(!self.state.split);
        if self.state.split {
            let stale = {
                let tab = self.state.panes[1].tab();
                matches!(tab.listing, Listing::Idle | Listing::Error(_)) || tab.dirty
            };
            if stale {
                self.state.panes[1].tab_mut().dirty = false;
                self.start_pane_load(1, cx);
            }
            self.state.status_text = "Dual pane".to_string();
        } else {
            self.state.status_text = self.status_for_active_tab();
        }
        self.focus_content(window, cx);
        cx.notify();
    }

    /// Switch between details and grid display.
    pub fn set_view_mode(&mut self, mode: ViewMode, cx: &mut Context<Self>) {
        if self.state.view_mode != mode {
            self.state.view_mode = mode;
            self.state.status_text = match mode {
                ViewMode::Details => "Details view".to_string(),
                ViewMode::Grid => "Grid view".to_string(),
            };
            cx.notify();
        }
    }

    pub fn action_view_details(&mut self, _: &ViewDetails, _: &mut Window, cx: &mut Context<Self>) {
        self.set_view_mode(ViewMode::Details, cx);
    }

    pub fn action_view_grid(&mut self, _: &ViewGrid, _: &mut Window, cx: &mut Context<Self>) {
        self.set_view_mode(ViewMode::Grid, cx);
    }

    /// Alt+P — toggle the preview panel and load content for the selection.
    pub fn action_toggle_preview(&mut self, _: &TogglePreview, window: &mut Window, cx: &mut Context<Self>) {
        self.state.preview.open = !self.state.preview.open;
        if self.state.preview.open {
            self.refresh_preview(cx);
            self.state.status_text = "Preview shown".to_string();
        } else {
            self.state.preview.content = PreviewContent::None;
            self.state.preview.target = None;
            self.state.preview.loading = false;
            self.state.status_text = self.status_for_active_tab();
        }
        self.focus_content(window, cx);
        cx.notify();
    }

    pub fn action_toggle_split(&mut self, _: &ToggleSplit, window: &mut Window, cx: &mut Context<Self>) {
        self.toggle_split(window, cx);
    }

    /// Close the preview panel (button in the panel header).
    pub fn close_preview(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.state.preview.open = false;
        self.state.preview.content = PreviewContent::None;
        self.state.preview.target = None;
        self.state.preview.loading = false;
        self.state.status_text = self.status_for_active_tab();
        self.focus_content(window, cx);
        cx.notify();
    }

    /// Load preview content for the active pane's selection (or the current
    /// folder when nothing is selected) on a background thread.
    pub fn refresh_preview(&mut self, cx: &mut Context<Self>) {
        if !self.state.preview.open {
            return;
        }
        let target = {
            let tab = self.state.active_tab();
            tab.selected
                .and_then(|i| tab.entries.get(i))
                .map(|e| e.path.clone())
                .unwrap_or_else(|| tab.current_path().to_path_buf())
        };
        self.state.preview.generation += 1;
        let generation = self.state.preview.generation;
        self.state.preview.loading = true;
        self.state.preview.target = Some(target.clone());
        cx.spawn(async move |this, cx| {
            let content = cx
                .background_executor()
                .spawn(async move { preview::load(&target) })
                .await;
            this.update(cx, |this, cx| {
                if this.state.preview.generation != generation {
                    return; // superseded by a newer selection
                }
                this.state.preview.loading = false;
                this.state.preview.content = content;
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    // -------------------------------------------------- phase 4: tab menu

    pub fn menu_tab_pin(&mut self, id: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.close_menu(cx);
        let pinned = self
            .state
            .active_pane_tabs()
            .iter()
            .find(|t| t.id == id)
            .map(|t| t.pinned)
            .unwrap_or(false);
        self.state.set_pinned(id, !pinned);
        self.state.status_text = if pinned {
            "Tab unpinned".to_string()
        } else {
            "Tab pinned".to_string()
        };
        self.focus_content(window, cx);
        cx.notify();
    }

    pub fn menu_tab_close(&mut self, id: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.close_menu(cx);
        self.close_tab(id, window, cx);
    }

    pub fn menu_tab_close_others(&mut self, id: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.close_menu(cx);
        self.state.close_other_tabs(id);
        self.activate_tab(id, window, cx);
    }

    // ---------------------------------------------------------------- escape

    /// Escape: close menu → close dialog → leave address edit mode.
    pub fn action_escape(&mut self, _: &Escape, window: &mut Window, cx: &mut Context<Self>) {
        if self.state.menu.is_some() {
            self.close_menu(cx);
            return;
        }
        if self.state.dialog.is_some() {
            self.cancel_dialog(window, cx);
            return;
        }
        if self.state.search.active {
            self.clear_search(window, cx);
            return;
        }
        if self.state.library.is_some() {
            self.state.reset_library();
            self.sync_location_fields(); // restore the sidebar highlight
            self.state.status_text = self.status_for_active_tab();
            self.focus_content(window, cx);
            cx.notify();
            return;
        }
        if self.state.archive.is_some() {
            self.state.close_archive();
            self.state.status_text = self.status_for_active_tab();
            self.focus_content(window, cx);
            cx.notify();
            return;
        }
        if self.state.address_editing {
            self.state.address_editing = false;
            let path = self.state.current_path.clone();
            self.address_input.update(cx, |input, cx| {
                input.set_content(path, cx);
            });
            self.focus_content(window, cx);
            cx.notify();
        }
    }

    /// Mark tabs showing a touched folder for reload; reload the active
    /// one right away.
    fn refresh_touched(&mut self, dirs: &[PathBuf], cx: &mut Context<Self>) {
        self.mark_index_dirty(dirs, cx);
        for tab in self.state.all_tabs_mut() {
            if dirs.contains(&tab.current_path().to_path_buf()) {
                tab.dirty = true;
            }
        }
        // Reload the visible tab of *each* pane when it shows a touched
        // directory — in dual-pane mode both listings are on screen.
        for pane in 0..2 {
            let touched = dirs.contains(&self.state.panes[pane].tab().current_path().to_path_buf());
            if touched {
                self.state.panes[pane].tab_mut().dirty = false;
                self.start_pane_load(pane, cx);
            }
        }
    }

    // -------------------------------------------------------- list actions

    /// Step back in the active tab's history.
    pub fn go_back(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.state.active_tab_mut().history.back() {
            self.load_current(window, cx);
        }
    }

    pub fn go_forward(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.state.active_tab_mut().history.forward() {
            self.load_current(window, cx);
        }
    }

    pub fn go_up(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // Inside an archive, Up/Backspace leaves the current folder.
        if let Some(archive) = &mut self.state.archive {
            if archive.go_up() {
                self.state.status_text = self.status_for_active_tab();
                self.focus_content(window, cx);
                cx.notify();
            } else {
                self.state.status_text =
                    format!("{} — at the archive root", archive.display_name);
                cx.notify();
            }
            return;
        }
        if self.state.active_tab_mut().history.up() {
            self.load_current(window, cx);
        } else {
            self.state.status_text = "Already at the top level".to_string();
            cx.notify();
        }
    }

    pub fn refresh(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.load_current(window, cx);
    }

    pub(crate) fn action_back(&mut self, _: &Back, window: &mut Window, cx: &mut Context<Self>) {
        self.go_back(window, cx);
    }

    pub(crate) fn action_forward(&mut self, _: &Forward, window: &mut Window, cx: &mut Context<Self>) {
        self.go_forward(window, cx);
    }

    pub(crate) fn action_up(&mut self, _: &Up, window: &mut Window, cx: &mut Context<Self>) {
        self.go_up(window, cx);
    }

    pub(crate) fn action_refresh(&mut self, _: &Refresh, window: &mut Window, cx: &mut Context<Self>) {
        self.refresh(window, cx);
    }

    // --------------------------------------------------------- global actions

    pub(crate) fn action_new_tab(&mut self, _: &NewTab, window: &mut Window, cx: &mut Context<Self>) {
        self.state.add_tab();
        self.state.address_editing = false;
        self.load_current(window, cx);
    }

    pub(crate) fn action_close_tab(&mut self, _: &CloseTab, window: &mut Window, cx: &mut Context<Self>) {
        let id = self.state.active_tab().id;
        self.close_tab(id, window, cx);
    }

    pub(crate) fn action_quit(&mut self, _: &Quit, _: &mut Window, cx: &mut Context<Self>) {
        cx.quit();
    }
}

/// Strip trailing separators while keeping roots (`/`, `C:\`) intact.
fn normalize_path(path: PathBuf) -> PathBuf {
    let text = path.to_string_lossy().into_owned();
    let trimmed = text.trim_end_matches(['/', '\\']);
    if trimmed.is_empty() || trimmed.ends_with(':') || trimmed.len() == text.len() {
        path
    } else {
        PathBuf::from(trimmed)
    }
}

impl Render for NovaApp {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        shell::render(self, window, cx)
    }
}

impl Focusable for NovaApp {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}
