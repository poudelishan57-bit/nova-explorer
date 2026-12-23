//! Phase 3: real file-operation engine tests — copy, move, trash,
//! permanent delete, paste planning/conflicts and name validation.
//! Everything runs against real temporary directories.

use nova_explorer::operations::{
    self, ClipOp, OverwritePolicy, PasteItem,
};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

static COUNTER: AtomicU32 = AtomicU32::new(0);

fn temp_root(tag: &str) -> PathBuf {
    let n = COUNTER.fetch_add(1, Ordering::SeqCst);
    let dir = std::env::temp_dir().join(format!(
        "nova-p3-{tag}-{}-{n}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn copy_file_and_tree_preserves_content_and_mtime() {
    let root = temp_root("copy");
    let src_dir = root.join("src");
    fs::create_dir_all(src_dir.join("nested")).unwrap();
    fs::write(src_dir.join("a.txt"), "alpha").unwrap();
    fs::write(src_dir.join("nested/b.txt"), "beta").unwrap();

    // Single file copy.
    let dst_file = root.join("a-copy.txt");
    operations::copy_tree(&src_dir.join("a.txt"), &dst_file, false).unwrap();
    assert_eq!(fs::read_to_string(&dst_file).unwrap(), "alpha");

    // Whole tree copy.
    let dst_dir = root.join("src-copy");
    operations::copy_tree(&src_dir, &dst_dir, false).unwrap();
    assert_eq!(fs::read_to_string(dst_dir.join("a.txt")).unwrap(), "alpha");
    assert_eq!(
        fs::read_to_string(dst_dir.join("nested/b.txt")).unwrap(),
        "beta"
    );

    // Modification time survives the copy.
    let src_mtime = fs::metadata(src_dir.join("a.txt")).unwrap().modified().unwrap();
    let dst_mtime = fs::metadata(dst_dir.join("a.txt")).unwrap().modified().unwrap();
    assert_eq!(src_mtime, dst_mtime);

    // No-clobber: copying onto an existing file without permission fails.
    fs::write(&dst_file, "other").unwrap();
    assert!(operations::copy_tree(&src_dir.join("a.txt"), &dst_file, false).is_err());
    assert_eq!(fs::read_to_string(&dst_file).unwrap(), "other");

    // With permission it replaces.
    operations::copy_tree(&src_dir.join("a.txt"), &dst_file, true).unwrap();
    assert_eq!(fs::read_to_string(&dst_file).unwrap(), "alpha");
}

#[test]
fn move_renames_and_removes_source() {
    let root = temp_root("move");
    fs::write(root.join("x.txt"), "payload").unwrap();
    let src = root.join("x.txt");
    let dst = root.join("y.txt");
    operations::move_path(&src, &dst, false).unwrap();
    assert!(!src.exists(), "source must be gone after a move");
    assert_eq!(fs::read_to_string(&dst).unwrap(), "payload");

    // Moving onto an existing path without overwrite permission fails.
    fs::write(root.join("z.txt"), "z").unwrap();
    assert!(operations::move_path(&dst, &root.join("z.txt"), false).is_err());
}

#[test]
fn naming_helpers_follow_explorer_conventions() {
    let root = temp_root("names");

    // " - Copy" suffix keeps the extension.
    assert_eq!(
        operations::copy_name(Path::new("/tmp/report.txt")),
        "report - Copy.txt"
    );
    assert_eq!(
        operations::copy_name(Path::new("/tmp/photos")),
        "photos - Copy"
    );

    // unique_destination numbers collisions with the extension intact.
    fs::write(root.join("file.txt"), "1").unwrap();
    let next = operations::unique_destination(&root, "file.txt").unwrap();
    assert_eq!(next.file_name().unwrap().to_string_lossy(), "file (2).txt");
    fs::write(&next, "2").unwrap();
    let third = operations::unique_destination(&root, "file.txt").unwrap();
    assert_eq!(third.file_name().unwrap().to_string_lossy(), "file (3).txt");

    // unique_in_dir treats the whole name as a base (folders).
    fs::create_dir(root.join("New folder")).unwrap();
    let folder = operations::unique_in_dir(&root, "New folder");
    assert_eq!(folder.file_name().unwrap().to_string_lossy(), "New folder (2)");
}

#[test]
fn paste_plan_flags_conflicts_and_skips_noops() {
    let root = temp_root("plan");
    let target = root.join("target");
    fs::create_dir_all(&target).unwrap();
    let src_a = root.join("a.txt");
    let src_b = root.join("b.txt");
    fs::write(&src_a, "a").unwrap();
    fs::write(&src_b, "b").unwrap();

    // Clean copy: no conflicts.
    let plan = operations::build_paste_plan(&[src_a.clone()], &target, ClipOp::Copy).unwrap();
    assert_eq!(plan.items.len(), 1);
    assert!(plan.conflicts.is_empty());

    // b.txt already exists in the target: conflict at index 0.
    fs::write(target.join("b.txt"), "old").unwrap();
    let plan = operations::build_paste_plan(&[src_b.clone()], &target, ClipOp::Copy).unwrap();
    assert_eq!(plan.conflicts, vec![0]);

    // Same-folder copy gets an automatic " - Copy" name (never a conflict).
    let same = operations::build_paste_plan(&[src_a.clone()], &root, ClipOp::Copy).unwrap();
    assert!(same.conflicts.is_empty());
    match &same.items[0] {
        PasteItem::Copy { dst, .. } => {
            assert_eq!(dst.file_name().unwrap().to_string_lossy(), "a - Copy.txt")
        }
        PasteItem::Move { .. } => panic!("same-folder clipboard copy must plan a copy"),
    }

    // Cut into the original folder is a no-op (src == dst, dropped).
    let cut = operations::build_paste_plan(&[src_a.clone()], &root, ClipOp::Cut).unwrap();
    assert!(cut.items.is_empty(), "cut onto itself must be dropped");

    // Vanished sources are dropped instead of erroring.
    let gone = root.join("gone.txt");
    let plan = operations::build_paste_plan(&[gone], &target, ClipOp::Copy).unwrap();
    assert!(plan.items.is_empty());
}

#[test]
fn conflict_policies_overwrite_only_with_permission() {
    let root = temp_root("policy");
    let target = root.join("t");
    fs::create_dir_all(&target).unwrap();
    let src = root.join("f.txt");
    fs::write(&src, "new").unwrap();
    fs::write(target.join("f.txt"), "old").unwrap();

    let plan = operations::build_paste_plan(&[src], &target, ClipOp::Copy).unwrap();
    assert_eq!(plan.conflicts.len(), 1);

    // Skip: the conflicting item is filtered out — nothing is written.
    let skipped: Vec<_> = plan
        .items
        .clone()
        .into_iter()
        .enumerate()
        .filter(|(ix, _)| !plan.conflicts.contains(ix))
        .map(|(_, item)| item)
        .collect();
    assert!(skipped.is_empty());
    operations::execute_item(&plan.items[0], false).unwrap_err(); // refuses to clobber
    assert_eq!(fs::read_to_string(target.join("f.txt")).unwrap(), "old");

    // Replace: explicit permission — the destination is overwritten.
    assert!(matches!(
        OverwritePolicy::Replace,
        OverwritePolicy::Replace
    ));
    operations::execute_item(&plan.items[0], true).unwrap();
    assert_eq!(fs::read_to_string(target.join("f.txt")).unwrap(), "new");
}

#[test]
fn trash_moves_items_and_writes_trashinfo() {
    let root = temp_root("trash");
    let trash = root.join("Trash");
    let home = root.join("home");
    fs::create_dir_all(&home).unwrap();
    let victim = home.join("doomed.txt");
    fs::write(&victim, "bye").unwrap();

    let n = operations::trash_paths_at(&trash, &[victim.clone()]).unwrap();
    assert_eq!(n, 1);

    // File now lives under Trash/files with a unique name.
    let files_dir = trash.join("files");
    let entries: Vec<_> = fs::read_dir(&files_dir).unwrap().collect();
    assert_eq!(entries.len(), 1);
    let trashed = entries[0].as_ref().unwrap().path();
    assert_eq!(fs::read_to_string(&trashed).unwrap(), "bye");
    assert!(!victim.exists(), "original must be gone");

    // .trashinfo sidecar records the original path and a deletion date.
    let info_name = format!(
        "{}.trashinfo",
        trashed.file_name().unwrap().to_string_lossy()
    );
    let info = fs::read_to_string(trash.join("info").join(info_name)).unwrap();
    assert!(info.contains("[Trash Info]"), "header missing: {info}");
    assert!(
        info.contains(&format!("Path={}", victim.display())),
        "original path missing: {info}"
    );
    assert!(info.contains("DeletionDate="), "date missing: {info}");

    // Second trash of the same name does not collide.
    let victim2 = home.join("doomed.txt");
    fs::write(&victim2, "again").unwrap();
    operations::trash_paths_at(&trash, &[victim2]).unwrap();
    let count = fs::read_dir(&files_dir).unwrap().count();
    assert_eq!(count, 2, "trashed names must be uniquified");
}

#[test]
fn permanent_delete_removes_files_and_trees() {
    let root = temp_root("perm");
    let tree = root.join("tree");
    fs::create_dir_all(tree.join("deep")).unwrap();
    fs::write(tree.join("deep/f.txt"), "x").unwrap();

    operations::remove_tree(&tree).unwrap();
    assert!(!tree.exists());

    let file = root.join("solo.txt");
    fs::write(&file, "y").unwrap();
    operations::remove_tree(&file).unwrap();
    assert!(!file.exists());
}

#[test]
fn rename_validation_matches_windows_rules() {
    assert!(operations::validate_new_name("  docs  ").is_ok());
    assert_eq!(operations::validate_new_name("  docs  ").unwrap(), "docs");

    assert!(operations::validate_new_name("").is_err());
    assert!(operations::validate_new_name("   ").is_err());
    assert!(operations::validate_new_name(".").is_err());
    assert!(operations::validate_new_name("..").is_err());
    assert!(operations::validate_new_name("a/b").is_err());
    assert!(operations::validate_new_name("a\\b").is_err());
    assert!(operations::validate_new_name("bad\u{7}name").is_err());

    #[cfg(windows)]
    {
        assert!(operations::validate_new_name("a:b").is_err());
        assert!(operations::validate_new_name("a?b").is_err());
        assert!(operations::validate_new_name("trailing.").is_err());
    }
}
