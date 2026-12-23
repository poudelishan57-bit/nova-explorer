//! Real file operations: copy, move, trash (Recycle Bin), permanent
//! delete, rename validation and conflict-safe paste planning.
//!
//! Everything here is synchronous and side-effecting on the real filesystem —
//! callers run it on background threads. Nothing is simulated.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// What the clipboard holds.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ClipOp {
    Cut,
    Copy,
}

#[derive(Clone, Debug)]
pub struct ClipboardEntry {
    pub op: ClipOp,
    pub paths: Vec<PathBuf>,
}

/// One unit of work in a paste.
#[derive(Clone, Debug)]
pub enum PasteItem {
    Copy { src: PathBuf, dst: PathBuf },
    Move { src: PathBuf, dst: PathBuf },
}

/// A fully planned paste: top-level conflicts are known before any byte is
/// written, so the user is asked first (never a silent overwrite).
#[derive(Clone, Debug)]
pub struct PastePlan {
    pub items: Vec<PasteItem>,
    /// Indexes into `items` whose destination already exists.
    pub conflicts: Vec<usize>,
}

/// How to treat conflicting destinations.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum OverwritePolicy {
    /// Overwrite conflicting destinations (explicit user permission).
    Replace,
    /// Leave conflicting destinations alone; paste the rest.
    Skip,
}

/// Build the paste plan for `paths` (from the clipboard) into `target`.
///
/// * Same-folder copy gets an automatic " - Copy" suffix (Explorer style).
/// * Cut into the original folder is a no-op (dropped from the plan).
/// * Conflicts are top-level destination-exists checks only; nothing is
///   written here.
pub fn build_paste_plan(paths: &[PathBuf], target: &Path, op: ClipOp) -> io::Result<PastePlan> {
    let mut items = Vec::new();
    let mut conflicts = Vec::new();

    for src in paths {
        if !src.exists() {
            continue; // vanished since the clipboard was filled
        }
        let Some(name) = src.file_name() else { continue };
        let mut dst = target.join(name);
        if op == ClipOp::Copy && src.parent() == Some(target) {
            // Same folder: Explorer-style "name - Copy.ext" (computed
            // before the self-paste check so a copy never cancels itself).
            dst = unique_destination(target, &copy_name(src))?;
        }
        if src == &dst {
            continue; // cut pasted onto itself: nothing to do
        }

        if dst.exists() {
            conflicts.push(items.len());
        }
        items.push(match op {
            ClipOp::Copy => PasteItem::Copy {
                src: src.clone(),
                dst,
            },
            ClipOp::Cut => PasteItem::Move {
                src: src.clone(),
                dst,
            },
        });
    }

    Ok(PastePlan { items, conflicts })
}

/// "report.txt" -> "report - Copy.txt"; "photos" -> "photos - Copy".
pub fn copy_name(src: &Path) -> String {
    let raw = src
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "item".to_string());
    match src.extension() {
        Some(ext) => {
            let stem = raw
                .strip_suffix(&format!(".{}", ext.to_string_lossy()))
                .unwrap_or(&raw);
            format!("{stem} - Copy.{}", ext.to_string_lossy())
        }
        None => format!("{raw} - Copy"),
    }
}

/// First free name in `dir`: "name.ext", "name (2).ext", "name (3).ext"…
pub fn unique_destination(dir: &Path, desired: &str) -> io::Result<PathBuf> {
    let first = dir.join(desired);
    if !first.exists() {
        return Ok(first);
    }
    let (stem, ext) = match desired.rfind('.') {
        Some(ix) if ix > 0 => (&desired[..ix], &desired[ix..]),
        _ => (desired, ""),
    };
    for n in 2..10_000 {
        let candidate = dir.join(format!("{stem} ({n}){ext}"));
        if !candidate.exists() {
            return Ok(candidate);
        }
    }
    Err(io::Error::new(
        io::ErrorKind::AlreadyExists,
        "too many similarly named items",
    ))
}

/// First free *folder* name appending to the whole base ("New folder",
/// "New folder (2)"…). Dots are not treated as extensions.
pub fn unique_in_dir(dir: &Path, base: &str) -> PathBuf {
    let first = dir.join(base);
    if !first.exists() {
        return first;
    }
    for n in 2..10_000 {
        let candidate = dir.join(format!("{base} ({n})"));
        if !candidate.exists() {
            return candidate;
        }
    }
    first
}

/// Execute one planned item. `overwrite` is only true for items the user
/// explicitly approved via the conflict dialog.
pub fn execute_item(item: &PasteItem, overwrite: bool) -> io::Result<()> {
    match item {
        PasteItem::Copy { src, dst } => copy_tree(src, dst, overwrite),
        PasteItem::Move { src, dst } => move_path(src, dst, overwrite),
    }
}

/// Recursively copy a file or directory. Existing inner files are only
/// replaced when `overwrite` is true; otherwise they are left untouched.
pub fn copy_tree(src: &Path, dst: &Path, overwrite: bool) -> io::Result<()> {
    if !src.is_dir() {
        if dst.exists() && !overwrite {
            return Err(io::Error::new(
                io::ErrorKind::AlreadyExists,
                dst.display().to_string(),
            ));
        }
        if let Some(parent) = dst.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::copy(src, dst)?;
        // Preserve the modification time like Explorer does.
        if let Ok(times) = src.metadata().and_then(|m| m.modified()) {
            if let Ok(file) = fs::OpenOptions::new().write(true).open(dst) {
                let _ = file.set_times(fs::FileTimes::new().set_modified(times));
            }
        }
        return Ok(());
    }

    if dst.exists() && !dst.is_dir() {
        if !overwrite {
            return Err(io::Error::new(
                io::ErrorKind::AlreadyExists,
                dst.display().to_string(),
            ));
        }
        fs::remove_file(dst)?;
    }
    fs::create_dir_all(dst)?;
    for entry in fs::read_dir(src)? {
        let entry = entry?;
        let from = entry.path();
        let to = dst.join(entry.file_name());
        if to.exists() && !overwrite {
            if from.is_dir() {
                copy_tree(&from, &to, false)?;
            }
            // Existing file without permission to overwrite: leave it.
            continue;
        }
        copy_tree(&from, &to, overwrite)?;
    }
    Ok(())
}

/// Move a file or directory, falling back to copy+delete across
/// filesystems (EXDEV).
pub fn move_path(src: &Path, dst: &Path, overwrite: bool) -> io::Result<()> {
    if dst.exists() {
        if !overwrite {
            return Err(io::Error::new(
                io::ErrorKind::AlreadyExists,
                dst.display().to_string(),
            ));
        }
        remove_tree(dst)?;
    }
    match fs::rename(src, dst) {
        Ok(()) => Ok(()),
        Err(err) if err.kind() == io::ErrorKind::CrossesDevices => {
            copy_tree(src, dst, overwrite)?;
            remove_tree(src)
        }
        Err(err) => Err(err),
    }
}

/// Delete a file or directory tree permanently.
pub fn remove_tree(path: &Path) -> io::Result<()> {
    if path.is_dir() {
        fs::remove_dir_all(path)
    } else {
        fs::remove_file(path)
    }
}

// ----------------------------------------------------------------- trash

/// Move items to the trash: the Recycle Bin on Windows
/// (`SHFileOperationW` + `FOF_ALLOWUNDO`), the XDG freedesktop trash
/// everywhere else. Returns how many items were trashed.
pub fn trash_paths(paths: &[PathBuf]) -> io::Result<usize> {
    #[cfg(windows)]
    {
        trash_paths_windows(paths)
    }
    #[cfg(not(windows))]
    {
        let root = default_trash_root();
        trash_paths_at(&root, paths)
    }
}

/// Same as [`trash_paths`] with an explicit trash root (tests use this).
pub fn trash_paths_at(root: &Path, paths: &[PathBuf]) -> io::Result<usize> {
    let files_dir = root.join("files");
    let info_dir = root.join("info");
    fs::create_dir_all(&files_dir)?;
    fs::create_dir_all(&info_dir)?;

    let mut count = 0;
    for path in paths {
        if !path.exists() {
            continue;
        }
        let Some(name) = path.file_name() else { continue };
        let name = name.to_string_lossy().into_owned();
        let target = unique_destination(&files_dir, &name)?;

        // Move into the trash (cross-device safe).
        move_path(path, &target, false)?;

        // Freedesktop .trashinfo sidecar.
        let info_name = format!(
            "{}.trashinfo",
            target
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or(name)
        );
        let original = path.to_string_lossy();
        let stamp = chrono::Local::now().format("%Y-%m-%dT%H:%M:%S");
        let body = format!("[Trash Info]\nPath={original}\nDeletionDate={stamp}\n");
        fs::write(info_dir.join(info_name), body)?;
        count += 1;
    }
    Ok(count)
}

#[cfg(not(windows))]
fn default_trash_root() -> PathBuf {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/tmp"))
        .join(".local/share/Trash")
}

#[cfg(windows)]
fn default_trash_root() -> PathBuf {
    // Not used on Windows — `trash_paths` calls the shell there.
    PathBuf::new()
}

/// Windows: send to the Recycle Bin via SHFileOperationW (FOF_ALLOWUNDO).
/// Declared by hand so we keep the zero-dependency policy. The struct
/// layout mirrors SHFILEOPSTRUCTW (verified field-by-field in the Phase 8
/// compatibility audit); this environment can cross-compile but not run
/// Windows binaries, so runtime behavior on Windows is documented as
/// untested in the release notes.
#[cfg(windows)]
pub fn trash_paths_windows(paths: &[PathBuf]) -> io::Result<usize> {
    use std::os::windows::ffi::OsStrExt;

    if paths.is_empty() {
        return Ok(0);
    }
    let mut wide: Vec<u16> = Vec::new();
    for p in paths {
        wide.extend(p.as_os_str().encode_wide());
        wide.push(0);
    }
    wide.push(0); // double-null terminates the list

    #[repr(C)]
    struct ShFileOpStructW {
        hwnd: *mut std::ffi::c_void,
        w_func: u32,
        p_from: *const u16,
        p_to: *const u16,
        f_flags: u16,
        f_any_operations_aborted: i32,
        h_name_mappings: *mut std::ffi::c_void,
        lpsz_progress_title: *const u16,
    }

    const FO_DELETE: u32 = 3;
    const FOF_ALLOWUNDO: u16 = 0x40;
    const FOF_NOCONFIRMATION: u16 = 0x10;
    const FOF_SILENT: u16 = 0x0004;

    #[link(name = "shell32")]
    unsafe extern "system" {
        fn SHFileOperationW(op: *mut ShFileOpStructW) -> i32;
    }

    let mut op = ShFileOpStructW {
        hwnd: std::ptr::null_mut(),
        w_func: FO_DELETE,
        p_from: wide.as_ptr(),
        p_to: std::ptr::null(),
        f_flags: FOF_ALLOWUNDO | FOF_NOCONFIRMATION | FOF_SILENT,
        f_any_operations_aborted: 0,
        h_name_mappings: std::ptr::null_mut(),
        lpsz_progress_title: std::ptr::null(),
    };
    let rc = unsafe { SHFileOperationW(&mut op) };
    if rc == 0 && op.f_any_operations_aborted == 0 {
        Ok(paths.len())
    } else {
        Err(io::Error::new(
            io::ErrorKind::Other,
            format!("Recycle Bin operation failed ({rc})"),
        ))
    }
}

// ------------------------------------------------------------- validation

/// Validate a user-typed folder/file name. Returns `Err(message)` when the
/// name cannot be used.
pub fn validate_new_name(name: &str) -> Result<String, String> {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return Err("Name cannot be empty".into());
    }
    if trimmed == "." || trimmed == ".." {
        return Err("\".\" and \"..\" are not allowed".into());
    }
    if trimmed.contains('/') || trimmed.contains('\\') {
        return Err("Names cannot contain slashes".into());
    }
    if trimmed.chars().any(|c| c.is_control()) {
        return Err("Names cannot contain control characters".into());
    }
    #[cfg(windows)]
    {
        if trimmed.contains(['<', '>', ':', '"', '|', '?', '*']) {
            return Err("Names cannot contain < > : \" | ? *".into());
        }
        if trimmed.ends_with('.') || trimmed.ends_with(' ') {
            return Err("Names cannot end with a dot or space".into());
        }
    }
    Ok(trimmed.to_string())
}
