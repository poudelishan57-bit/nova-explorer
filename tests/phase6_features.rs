//! Phase 6: library views (recent/favorites), archive state, settings
//! persistence and shortcut/properties integration at the state level.

use nova_explorer::app::state::{AppState, LibraryKind};
use nova_explorer::archive::{self, ArchiveEntry};
use nova_explorer::config;
use nova_explorer::settings::{Settings, ThemeMode};
use std::path::PathBuf;

fn app() -> AppState {
    AppState::new("/tmp".to_string())
}

fn temp_file(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("nova-p6-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(tag);
    std::fs::write(&path, b"x").unwrap();
    path
}

// ── Recent / Favorites ──────────────────────────────────────────────────

#[test]
fn recent_view_reflects_recorded_files() {
    let mut state = app();
    let a = temp_file("recent-a.txt");
    let b = temp_file("recent-b.txt");

    state.record_recent(&a);
    state.record_recent(&b);
    state.record_recent(&a); // MRU: a moves back to the front
    assert_eq!(state.cfg.recent[0], a);

    state.begin_library(LibraryKind::Recent);
    let lib = state.library.as_ref().unwrap();
    assert_eq!(lib.kind, LibraryKind::Recent);
    assert_eq!(lib.items.len(), 2);
    assert_eq!(lib.items[0].path, a, "most recent first");
    assert_eq!(lib.items[0].name, "recent-a.txt");

    // Opening a new file while the view is open refreshes it live.
    let c = temp_file("recent-c.txt");
    state.record_recent(&c);
    let lib = state.library.as_ref().unwrap();
    assert_eq!(lib.items[0].path, c);
    assert_eq!(lib.items.len(), 3);
}

#[test]
fn favorites_toggle_updates_open_view() {
    let mut state = app();
    let dir = temp_file("fav-target");
    assert!(state.toggle_favorite(&dir));
    assert!(state.cfg.is_favorite(&dir));

    state.begin_library(LibraryKind::Favorites);
    assert_eq!(state.library.as_ref().unwrap().items.len(), 1);

    // Removing the favorite while the view is open clears the row.
    assert!(!state.toggle_favorite(&dir));
    assert!(state.library.as_ref().unwrap().items.is_empty());

    let _ = std::fs::remove_file(&dir);
}

#[test]
fn library_and_search_are_mutually_exclusive() {
    let mut state = app();
    state.search.active = true;
    state.begin_library(LibraryKind::Recent);
    assert!(!state.search.active, "library view replaces search");
    assert!(state.library.is_some());

    state.reset_library();
    assert!(state.library.is_none());
}

#[test]
fn vanished_paths_are_skipped_not_crashing() {
    let mut state = app();
    state
        .cfg
        .recent
        .push(PathBuf::from("/definitely/not/here/nova.txt"));
    state.begin_library(LibraryKind::Recent);
    assert_eq!(state.library.as_ref().unwrap().items.len(), 0);
}

// ── Archive state ───────────────────────────────────────────────────────

fn sample_members() -> Vec<ArchiveEntry> {
    let mk = |path: &str, is_dir: bool| ArchiveEntry {
        path: path.to_string(),
        name: path.rsplit('/').next().unwrap().to_string(),
        is_dir,
        size: if is_dir { 0 } else { 10 },
        modified: None,
    };
    vec![
        mk("readme.txt", false),
        mk("src", true),
        mk("src/main.rs", false),
        mk("src/lib", true),
        mk("src/lib/util.rs", false),
        mk("assets/logo.png", false), // implies assets/ dir
    ]
}

#[test]
fn archive_root_listing_shows_children() {
    let mut state = app();
    let st = nova_explorer::app::state::ArchiveState::open(
        PathBuf::from("/tmp/backup.zip"),
        sample_members(),
    );
    // Direct children at root: readme.txt, src, assets (implied).
    let names: Vec<&str> = st.visible.iter().map(|e| e.name.as_str()).collect();
    assert_eq!(names, vec!["assets", "src", "readme.txt"], "dirs first");
    assert!(st.visible[0].is_dir && st.visible[1].is_dir);
    assert_eq!(st.breadcrumb(), "backup.zip");

    state.archive = Some(st);
    let archive = state.archive.as_mut().unwrap();
    assert!(archive.descend("src"));
    let names: Vec<&str> = archive.visible.iter().map(|e| e.name.as_str()).collect();
    assert_eq!(names, vec!["lib", "main.rs"]);
    assert_eq!(archive.breadcrumb(), "backup.zip / src");

    assert!(archive.descend("lib"));
    assert_eq!(archive.visible.len(), 1);
    assert_eq!(archive.visible[0].name, "util.rs");

    assert!(archive.go_up());
    assert_eq!(archive.prefix, "src");
    assert!(archive.go_up());
    assert_eq!(archive.prefix, "");
    assert!(!archive.go_up(), "already at the archive root");
    assert!(!archive.descend("nope"), "unknown folder refused");
}

#[test]
fn open_archive_from_state_lists_real_zip() {
    let zip = std::env::temp_dir().join(format!("nova-p6-{}.zip", std::process::id()));
    let _ = std::fs::remove_file(&zip);
    archive::write_zip(&zip, &[("a.txt", b"hello"), ("dir/b.txt", b"world")]).unwrap();

    let mut state = app();
    state.open_archive(zip.clone()).expect("archive opens");
    let st = state.archive.as_ref().unwrap();
    assert_eq!(st.display_name, zip.file_name().unwrap().to_string_lossy());
    let names: Vec<&str> = st.visible.iter().map(|e| e.name.as_str()).collect();
    assert_eq!(names, vec!["dir", "a.txt"]);
    state.close_archive();
    assert!(state.archive.is_none());
    let _ = std::fs::remove_file(&zip);
}

#[test]
fn open_archive_rejects_non_zip() {
    let mut state = app();
    let bogus = std::env::temp_dir().join(format!("nova-p6-{}.txt", std::process::id()));
    std::fs::write(&bogus, b"not a zip").unwrap();
    assert!(state.open_archive(bogus.clone()).is_err());
    assert!(state.archive.is_none());
    let _ = std::fs::remove_file(&bogus);
}

// ── Settings persistence ────────────────────────────────────────────────

#[test]
fn settings_survive_a_save_load_cycle() {
    let path = std::env::temp_dir().join(format!("nova-p6-set-{}.conf", std::process::id()));
    let _ = std::fs::remove_file(&path);

    let mut cfg = config::Config::default();
    let mut s = Settings::default();
    s.theme_mode = ThemeMode::Gray;
    s.show_hidden = true;
    s.sidebar_width = 300.0;
    s.apply_to(&mut cfg);
    config::save(&path, &cfg).unwrap();

    let loaded = config::load(&path);
    let s2 = Settings::from_config(&loaded);
    assert_eq!(s2.theme_mode, ThemeMode::Gray);
    assert!(s2.show_hidden);
    assert_eq!(s2.sidebar_width, 300.0);
    let _ = std::fs::remove_file(&path);
}

#[test]
fn app_state_starts_from_disk_config() {
    // AppState::new keeps defaults; NovaApp::new applies the disk config —
    // verify the translation it performs is lossless for a full config.
    let mut cfg = config::Config::default();
    cfg.set("theme", "light");
    cfg.set("show_hidden", "true");
    cfg.set("accent", "3");
    let s = Settings::from_config(&cfg);
    assert_eq!(s.theme_mode, ThemeMode::Light);
    assert!(s.show_hidden);
    assert_eq!(s.accent_index, 3);

    let state = app();
    assert!(!state.settings.show_hidden, "fresh state starts hidden-off");
    assert!(state.library.is_none());
    assert!(state.archive.is_none());
    assert!(state.properties.is_none());
}

#[test]
fn archive_members_sort_naturally() {
    let dir = std::env::temp_dir().join(format!("nova-p6-zip-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&dir);
    let zip = dir.join("nat.zip");
    let files: Vec<(&str, &[u8])> = vec![
        ("file10.txt", b"x".as_slice()),
        ("file2.txt", b"x".as_slice()),
        ("File1.txt", b"x".as_slice()),
    ];
    nova_explorer::archive::write_zip(&zip, &files).unwrap();

    let mut state = AppState::new("/tmp".to_string());
    state.open_archive(zip.clone()).unwrap();
    let lib = state.archive.as_ref().unwrap();
    let names: Vec<&str> = lib.visible.iter().map(|e| e.name.as_str()).collect();
    // Case-insensitive natural order: File1 < file2 < file10.
    assert_eq!(names, ["File1.txt", "file2.txt", "file10.txt"]);

    let _ = std::fs::remove_dir_all(&dir);
}
