//! File and folder properties for the Properties dialog (Phase 6).
//!
//! `describe` only stats the path itself (fast, UI-safe). Recursive size
//! and child counts for folders run on the background executor via
//! [`measure_dir`], which is capped so a huge tree can never hang.

use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// Cap for the recursive folder measurement walk.
pub const MEASURE_CAP: usize = 200_000;

/// Monotonic id for Properties measurements — a new dialog invalidates
/// any measurement still in flight for the previous one.
pub fn next_generation() -> u64 {
    use std::sync::atomic::{AtomicU64, Ordering};
    static SEQ: AtomicU64 = AtomicU64::new(0);
    SEQ.fetch_add(1, Ordering::Relaxed)
}

/// Everything the Properties dialog shows for one path.
#[derive(Debug, Clone, PartialEq)]
pub struct PropertiesInfo {
    pub path: PathBuf,
    pub name: String,
    pub is_dir: bool,
    /// Type label from `filesystem::kind_label`.
    pub kind: String,
    /// Parent folder display path.
    pub location: String,
    /// File size in bytes; for folders the recursive total once
    /// `measure_complete` is true (0 while still calculating).
    pub size: u64,
    /// Files found under a folder (0 for files / while calculating).
    pub child_files: usize,
    /// Folders found under a folder.
    pub child_dirs: usize,
    /// False while a folder's recursive size is still being computed.
    pub measure_complete: bool,
    pub modified: Option<SystemTime>,
    pub created: Option<SystemTime>,
    pub readonly: bool,
    /// Unix permission bits (e.g. 0o644), None on other platforms.
    pub unix_mode: Option<u32>,
}

/// Stat one path — no recursion, safe to call from the UI thread.
pub fn describe(path: &Path) -> PropertiesInfo {
    let meta = std::fs::symlink_metadata(path);
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.display().to_string());
    let is_dir = meta.as_ref().map(|m| m.is_dir()).unwrap_or(false);
    let readonly = meta.as_ref().map(|m| m.permissions().readonly()).unwrap_or(false);
    #[cfg(unix)]
    let unix_mode = meta.as_ref().ok().map(|m| {
        use std::os::unix::fs::PermissionsExt;
        m.permissions().mode() & 0o7777
    });
    #[cfg(not(unix))]
    let unix_mode: Option<u32> = None;

    PropertiesInfo {
        location: path
            .parent()
            .map(|p| p.display().to_string())
            .unwrap_or_default(),
        path: path.to_path_buf(),
        name,
        is_dir,
        kind: crate::filesystem::kind_label(
            path.file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .as_deref()
                .unwrap_or(""),
            is_dir,
        ),
        size: meta.as_ref().map(|m| m.len()).unwrap_or(0),
        child_files: 0,
        child_dirs: 0,
        measure_complete: !is_dir, // files are complete immediately
        modified: meta.as_ref().ok().and_then(|m| m.modified().ok()),
        created: meta.as_ref().ok().and_then(|m| m.created().ok()),
        readonly,
        unix_mode,
    }
}

/// Recursive measurement result for a folder.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct MeasureResult {
    pub bytes: u64,
    pub files: usize,
    pub dirs: usize,
    /// False when [`MEASURE_CAP`] stopped the walk early.
    pub complete: bool,
}

/// Walk `dir` summing file sizes and counting children. Runs on the
/// background executor; never follows symlinks.
pub fn measure_dir(dir: &Path) -> MeasureResult {
    if std::fs::metadata(dir).is_err() {
        return MeasureResult::default(); // vanished/missing root: incomplete
    }
    let mut out = MeasureResult {
        complete: true,
        ..Default::default()
    };
    let mut budget = MEASURE_CAP;
    walk(dir, &mut out, &mut budget);
    out
}

fn walk(dir: &Path, out: &mut MeasureResult, budget: &mut usize) {
    let Ok(read) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in read.flatten() {
        if *budget == 0 {
            out.complete = false;
            return;
        }
        *budget -= 1;
        let path = entry.path();
        let Ok(meta) = std::fs::symlink_metadata(&path) else {
            continue;
        };
        let ft = meta.file_type();
        if ft.is_symlink() {
            continue; // count links as neither file nor dir content
        }
        if ft.is_dir() {
            out.dirs += 1;
            walk(&path, out, budget);
            if !out.complete {
                return;
            }
        } else {
            out.files += 1;
            out.bytes = out.bytes.saturating_add(meta.len());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_tree(tag: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!("nova-props-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("sub")).unwrap();
        std::fs::write(root.join("a.txt"), vec![b'x'; 100]).unwrap();
        std::fs::write(root.join("sub/b.txt"), vec![b'y'; 50]).unwrap();
        root
    }

    #[test]
    fn describe_reads_basic_metadata() {
        let root = temp_tree("basic");
        let info = describe(&root.join("a.txt"));
        assert_eq!(info.name, "a.txt");
        assert!(!info.is_dir);
        assert_eq!(info.size, 100);
        assert!(info.measure_complete, "files are complete immediately");
        assert_eq!(info.kind, "Text document");
        assert_eq!(info.location, root.display().to_string());
        assert!(info.modified.is_some());
        assert!(info.unix_mode.is_some(), "unix test binary");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn measure_sums_recursively() {
        let root = temp_tree("measure");
        let m = measure_dir(&root);
        assert_eq!(m.bytes, 150);
        assert_eq!(m.files, 2);
        assert_eq!(m.dirs, 1);
        assert!(m.complete);

        let dir_info = describe(&root);
        assert!(dir_info.is_dir);
        assert!(!dir_info.measure_complete, "folders start incomplete");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn measure_handles_missing_path() {
        let m = measure_dir(Path::new("/definitely/not/here/nova"));
        assert_eq!(m, MeasureResult::default());
    }
}
