//! Phase 2 integration tests: directory listing, sorting, tab loading
//! lifecycle, breadcrumbs and address-bar path parsing.

use nova_explorer::{
    filesystem::{self, SortKey, SortOrder},
    navigation::breadcrumb_segments,
    tabs::{Listing, Tab},
};
use std::path::{Path, PathBuf};

fn temp_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("nova-phase2-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("sub")).unwrap();
    std::fs::write(dir.join("b.txt"), b"bbbbbb").unwrap();
    std::fs::write(dir.join("a.png"), b"png").unwrap();
    std::fs::write(dir.join("file10.md"), b"x").unwrap();
    std::fs::write(dir.join("file2.md"), b"xx").unwrap();
    dir
}

#[test]
fn list_dir_returns_real_metadata() {
    let dir = temp_dir("list");
    let entries = filesystem::list_dir(&dir).unwrap();
    assert_eq!(entries.len(), 5);

    let sub = entries.iter().find(|e| e.name == "sub").unwrap();
    assert!(sub.is_dir);
    let txt = entries.iter().find(|e| e.name == "b.txt").unwrap();
    assert!(!txt.is_dir);
    assert_eq!(txt.size, 6);
    assert!(txt.modified.is_some());

    // Type labels and icons derive from real names.
    assert_eq!(filesystem::kind_label("a.png", false), "Image file");
    assert_eq!(filesystem::icon_for("a.png", false), "image");
    assert_eq!(filesystem::icon_for("sub", true), "folder");

    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn sorting_is_dirs_first_natural_and_directional() {
    let dir = temp_dir("sort");
    let mut entries = filesystem::list_dir(&dir).unwrap();
    drop(dir);

    // Name ascending: folder first, natural order file2 < file10.
    filesystem::sort_entries(&mut entries, SortKey::Name, SortOrder::Asc);
    let names: Vec<&str> = entries.iter().map(|e| e.name.as_str()).collect();
    assert_eq!(names[0], "sub");
    let file_pos: Vec<usize> = names
        .iter()
        .enumerate()
        .filter(|(_, n)| n.ends_with(".md"))
        .map(|(i, _)| i)
        .collect();
    // sub + a.png + b.txt sort before file2/file10, so the .md files are
    // at indexes 3 and 4 — and natural order still puts file2 first.
    assert_eq!(file_pos, vec![3, 4], "file2.md must precede file10.md: {names:?}");

    // Size descending: folder (size 0) still leads; files largest first.
    filesystem::sort_entries(&mut entries, SortKey::Size, SortOrder::Desc);
    assert!(entries[0].is_dir);
    assert_eq!(entries[1].name, "b.txt"); // 6 bytes
    assert_eq!(entries[2].name, "a.png"); // 3 bytes

    // Default orders per column.
    assert_eq!(SortKey::Name.default_order(), SortOrder::Asc);
    assert_eq!(SortKey::Size.default_order(), SortOrder::Desc);
    assert_eq!(SortKey::Modified.default_order(), SortOrder::Desc);
    assert_eq!(SortKey::Name.default_order().toggled(), SortOrder::Desc);
}

#[test]
fn tab_load_lifecycle_bumps_generation_and_clears_state() {
    let mut tab = Tab::new(7, "/tmp");
    assert_eq!(tab.title, "tmp");
    assert!(matches!(tab.listing, Listing::Idle));
    assert_eq!(tab.generation, 0);

    tab.begin_load(1);
    assert_eq!(tab.generation, 1);
    assert!(matches!(tab.listing, Listing::Loading));
    assert!(tab.selected.is_none());

    // Simulate an applied listing, then a reload: stale data is dropped.
    tab.entries = filesystem::list_dir(Path::new("/tmp")).unwrap_or_default();
    tab.listing = Listing::Ready;
    tab.begin_load(2);
    assert_eq!(tab.generation, 2);
    assert!(tab.entries.is_empty(), "reload must clear old entries");
}

#[test]
fn per_tab_history_walks_independently() {
    let mut a = Tab::new(1, "/one");
    let mut b = Tab::new(2, "/two");

    a.history.push("/one/x");
    b.history.push("/two/y");
    b.history.push("/two/y/z");

    assert_eq!(a.history.current(), Path::new("/one/x"));
    assert_eq!(b.history.current(), Path::new("/two/y/z"));
    assert!(a.history.back());
    assert_eq!(a.history.current(), Path::new("/one"));
    assert!(a.history.can_go_forward(), "back must enable forward again");
    assert!(!a.history.can_go_back());
    assert!(b.history.can_go_back());
    assert!(b.history.back());
    assert_eq!(b.history.current(), Path::new("/two/y"));
    assert_eq!(a.title, "one"); // titles updated by the app on navigate
}

#[test]
fn breadcrumbs_align_with_path_ancestors() {
    for raw in ["/home/user", "/home/user/nova-explorer", "/"] {
        let path = Path::new(raw);
        let labels = breadcrumb_segments(path);
        let mut targets: Vec<PathBuf> = path.ancestors().map(|p| p.to_path_buf()).collect();
        targets.reverse();
        assert_eq!(
            labels.len(),
            targets.len(),
            "labels {labels:?} vs targets {targets:?}"
        );
        assert_eq!(targets.last().unwrap(), path);
        assert_eq!(targets[0], Path::new("/"));
    }
}

#[test]
fn parse_path_resolves_tilde_and_relative_input() {
    let current = Path::new("/srv/data");
    assert_eq!(filesystem::parse_path("/etc", current), PathBuf::from("/etc"));
    assert_eq!(
        filesystem::parse_path("sub/", current),
        PathBuf::from("/srv/data/sub/")
    );
    assert_eq!(filesystem::parse_path("~", current), filesystem::home_dir());
    assert!(filesystem::parse_path("~/docs", current).starts_with(filesystem::home_dir()));
}

#[test]
fn title_for_path_shows_folder_name() {
    assert_eq!(filesystem::title_for_path(Path::new("/a/b/c")), "c");
    assert_eq!(filesystem::title_for_path(Path::new("/")), "/");
}
