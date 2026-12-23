//! Background filename index.
//!
//! A depth- and entry-capped snapshot of every file and folder under a set
//! of roots, built off the UI thread and refreshed directory-by-directory
//! when file operations touch the filesystem. Everything stays in memory:
//! filenames never leave the machine.

use crate::filesystem::EntryMeta;
use std::path::{Path, PathBuf};

/// Hard cap on indexed entries — a huge tree can never hang the indexer.
pub const MAX_ENTRIES: usize = 100_000;
/// Hard cap on recursion depth (roots themselves count as depth 0).
pub const MAX_DEPTH: usize = 16;

/// One indexed file or folder plus its lowercased name for matching.
#[derive(Clone, Debug, PartialEq)]
pub struct IndexEntry {
    pub meta: EntryMeta,
    /// Lowercased filename (case-insensitive search without per-query work).
    pub name_lower: String,
}

/// Immutable snapshot of the indexed tree. Cheap to share behind an `Arc`;
/// refreshes produce a new snapshot or mutate a uniquely-owned one.
#[derive(Clone, Debug, PartialEq)]
pub struct FileIndex {
    pub entries: Vec<IndexEntry>,
    pub roots: Vec<PathBuf>,
    /// True when a cap stopped the walk early (results may be incomplete).
    pub truncated: bool,
    /// Bumped on every rebuild/refresh — lets callers detect staleness.
    pub generation: u64,
}

impl Default for FileIndex {
    fn default() -> Self {
        Self {
            entries: Vec::new(),
            roots: Vec::new(),
            truncated: false,
            generation: 0,
        }
    }
}

impl FileIndex {
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Index `roots` with the standard caps.
    pub fn build(roots: &[PathBuf]) -> Self {
        Self::build_with_limits(roots, MAX_ENTRIES, MAX_DEPTH)
    }

    /// Index `roots` with explicit caps (used by tests).
    pub fn build_with_limits(roots: &[PathBuf], max_entries: usize, max_depth: usize) -> Self {
        let mut entries = Vec::new();
        let mut truncated = false;
        for root in roots {
            if entries.len() >= max_entries {
                truncated = true;
                break;
            }
            collect(root, max_depth, max_entries, &mut entries, &mut truncated);
        }
        Self {
            entries,
            roots: roots.to_vec(),
            truncated,
            generation: 1,
        }
    }

    /// Replace everything under `dir` with a fresh scan. Used after file
    /// operations touch a folder; keeps the rest of the snapshot intact.
    pub fn reindex_dir(&mut self, dir: &Path) {
        self.entries.retain(|e| !e.meta.path.starts_with(dir));
        let mut truncated = self.truncated;
        collect(
            dir,
            MAX_DEPTH,
            MAX_ENTRIES,
            &mut self.entries,
            &mut truncated,
        );
        self.truncated = truncated;
        self.generation += 1;
    }
}

/// Depth-first walk of `dir`: push the directory itself, sort children by
/// name for deterministic order, then recurse into real (non-symlink)
/// subdirectories until a cap is hit.
fn collect(
    dir: &Path,
    depth_left: usize,
    max_entries: usize,
    out: &mut Vec<IndexEntry>,
    truncated: &mut bool,
) {
    if out.len() >= max_entries {
        *truncated = true;
        return;
    }
    let Ok(meta) = std::fs::symlink_metadata(dir) else {
        return;
    };
    if !meta.is_dir() {
        // Called on a file (shouldn't happen for roots) — index it directly.
        push_entry(dir, &meta, out);
        return;
    }
    // The directory itself (size 0 like the listings show).
    push_dir_entry(dir, out);

    let Ok(read) = std::fs::read_dir(dir) else {
        return;
    };
    let mut children: Vec<PathBuf> = read.filter_map(|e| e.ok().map(|e| e.path())).collect();
    children.sort();

    for child in children {
        if out.len() >= max_entries {
            *truncated = true;
            return;
        }
        let Ok(child_meta) = std::fs::symlink_metadata(&child) else {
            continue;
        };
        let file_type = child_meta.file_type();
        if file_type.is_symlink() {
            // Index the link itself but never follow it (no loops).
            push_entry(&child, &child_meta, out);
            continue;
        }
        if file_type.is_dir() {
            if depth_left == 0 {
                *truncated = true;
                continue;
            }
            collect(&child, depth_left - 1, max_entries, out, truncated);
        } else {
            push_entry(&child, &child_meta, out);
        }
    }
}

fn push_dir_entry(path: &Path, out: &mut Vec<IndexEntry>) {
    let name = file_name(path);
    out.push(IndexEntry {
        name_lower: name.to_lowercase(),
        meta: EntryMeta {
            name,
            path: path.to_path_buf(),
            is_dir: true,
            size: 0,
            modified: std::fs::symlink_metadata(path)
                .and_then(|m| m.modified())
                .ok(),
        },
    });
}

fn push_entry(path: &Path, meta: &std::fs::Metadata, out: &mut Vec<IndexEntry>) {
    let name = file_name(path);
    out.push(IndexEntry {
        name_lower: name.to_lowercase(),
        meta: EntryMeta {
            name,
            path: path.to_path_buf(),
            is_dir: meta.is_dir(),
            size: if meta.is_dir() { 0 } else { meta.len() },
            modified: meta.modified().ok(),
        },
    });
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.display().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("nova-idx-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn build_indexes_files_and_folders() {
        let root = temp_dir("build");
        std::fs::create_dir_all(root.join("sub")).unwrap();
        std::fs::write(root.join("a.txt"), b"hello").unwrap();
        std::fs::write(root.join("sub/b.txt"), b"world").unwrap();

        let index = FileIndex::build(&[root.clone()]);
        let names: Vec<&str> = index.entries.iter().map(|e| e.meta.name.as_str()).collect();
        assert!(
            index.entries.iter().any(|e| e.meta.path == root),
            "root itself is indexed"
        );
        assert!(names.contains(&"a.txt"));
        assert!(names.contains(&"sub"));
        assert!(names.contains(&"b.txt"));
        assert!(!index.truncated);
        assert_eq!(index.generation, 1);

        let a = index
            .entries
            .iter()
            .find(|e| e.meta.name == "a.txt")
            .unwrap();
        assert_eq!(a.name_lower, "a.txt");
        assert!(!a.meta.is_dir);
        assert_eq!(a.meta.size, 5);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn build_respects_entry_cap() {
        let root = temp_dir("cap");
        for i in 0..10 {
            std::fs::write(root.join(format!("f{i}.txt")), b"x").unwrap();
        }
        let index = FileIndex::build_with_limits(&[root.clone()], 4, 4);
        assert_eq!(index.entries.len(), 4);
        assert!(index.truncated);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn reindex_dir_picks_up_changes() {
        let root = temp_dir("refresh");
        std::fs::write(root.join("old.txt"), b"1").unwrap();
        let mut index = FileIndex::build(&[root.clone()]);
        assert!(index.entries.iter().any(|e| e.meta.name == "old.txt"));

        std::fs::remove_file(root.join("old.txt")).unwrap();
        std::fs::write(root.join("new.txt"), b"2").unwrap();
        index.reindex_dir(&root);

        let names: Vec<&str> = index.entries.iter().map(|e| e.meta.name.as_str()).collect();
        assert!(!names.contains(&"old.txt"), "deleted file is gone");
        assert!(names.contains(&"new.txt"), "new file appears");
        assert_eq!(index.generation, 2);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn symlinked_dirs_are_not_followed() {
        let root = temp_dir("nolink");
        std::fs::create_dir_all(root.join("real")).unwrap();
        std::fs::write(root.join("real/inner.txt"), b"x").unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(&root, root.join("loop")).unwrap();

        let index = FileIndex::build(&[root.clone()]);
        let names: Vec<&str> = index.entries.iter().map(|e| e.meta.name.as_str()).collect();
        assert!(names.contains(&"loop"), "the link itself is indexed");
        // The loop link must not have pulled the tree in an unbounded way:
        // depth cap keeps this finite, and "inner" appears exactly once.
        assert_eq!(
            names.iter().filter(|n| **n == "inner.txt").count(),
            1,
            "no duplicate via symlink loop"
        );
        let _ = std::fs::remove_dir_all(&root);
    }
}
