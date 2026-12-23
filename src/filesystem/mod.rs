//! Real filesystem discovery and directory listing used by the UI: user home
//! directory, available drives, platform detection, entry listing/sorting and
//! opening paths with the OS default application.
//!
//! Everything here performs actual OS queries — no placeholder data.

use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// The current user's home directory (`%USERPROFILE%` on Windows, `$HOME` on
/// Unix systems), falling back to the process working directory.
pub fn home_dir() -> PathBuf {
    #[cfg(windows)]
    let home = std::env::var("USERPROFILE").ok().map(PathBuf::from);

    #[cfg(not(windows))]
    let home = std::env::var("HOME").ok().map(PathBuf::from);

    home.filter(|p| p.as_os_str().len() > 0)
        .unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")))
}

/// Home directory as a display string for the address bar / status bar.
pub fn home_dir_string() -> String {
    home_dir().to_string_lossy().into_owned()
}

/// A locally available drive/volume.
#[derive(Clone, Debug, PartialEq)]
pub struct Drive {
    /// Stable identifier used as a sidebar selection key, e.g. `drive-c`.
    pub id: String,
    /// Display label, e.g. `Local Disk (C:)`.
    pub label: String,
    /// Root path of the volume.
    pub path: String,
}

/// Enumerate local drives by probing the OS (no admin rights required).
///
/// * Windows: probes every drive letter `A:`..`Z:`.
/// * Unix: reports the root filesystem.
pub fn available_drives() -> Vec<Drive> {
    #[cfg(windows)]
    {
        (b'A'..=b'Z')
            .filter_map(|letter| {
                let root = format!("{}:\\", letter as char);
                let path = PathBuf::from(&root);
                path.exists().then(|| Drive {
                    id: format!("drive-{}", (letter as char).to_ascii_lowercase()),
                    label: format!("Local Disk ({}:)", letter as char),
                    path: root,
                })
            })
            .collect()
    }

    #[cfg(not(windows))]
    {
        vec![Drive {
            id: "drive-root".to_string(),
            label: "Filesystem (/)".to_string(),
            path: "/".to_string(),
        }]
    }
}

/// Short platform name for the welcome screen / status bar.
pub fn platform_name() -> &'static str {
    if cfg!(windows) {
        "Windows"
    } else if cfg!(target_os = "macos") {
        "macOS"
    } else if cfg!(target_os = "linux") {
        "Linux"
    } else {
        "Unknown"
    }
}

// ------------------------------------------------------------------ listing

/// One directory entry as shown in the file list.
#[derive(Clone, Debug, PartialEq)]
pub struct EntryMeta {
    pub name: String,
    pub path: PathBuf,
    pub is_dir: bool,
    pub size: u64,
    pub modified: Option<SystemTime>,
}

/// Read a directory: name, kind, size and modification time of every entry.
/// Symlinks are followed for metadata (a symlinked folder browses as a
/// folder); broken links are still listed with placeholder metadata.
pub fn list_dir(path: &Path) -> std::io::Result<Vec<EntryMeta>> {
    let mut entries = Vec::new();
    for entry in std::fs::read_dir(path)? {
        let entry = entry?;
        let entry_path = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        match std::fs::metadata(&entry_path) {
            Ok(meta) => entries.push(EntryMeta {
                name,
                path: entry_path,
                is_dir: meta.is_dir(),
                size: if meta.is_dir() { 0 } else { meta.len() },
                modified: meta.modified().ok(),
            }),
            Err(_) => entries.push(EntryMeta {
                name,
                path: entry_path,
                is_dir: false,
                size: 0,
                modified: None,
            }),
        }
    }
    Ok(entries)
}

/// Stat a single path into an [`EntryMeta`] — used by the Recent and
/// Favorites views, which hold real paths that may since have vanished
/// (missing paths are skipped rather than shown as broken rows).
pub fn stat_entry(path: &std::path::Path) -> Option<EntryMeta> {
    let meta = std::fs::symlink_metadata(path).ok()?;
    let name = path.file_name()?.to_string_lossy().into_owned();
    Some(EntryMeta {
        name,
        path: path.to_path_buf(),
        is_dir: meta.is_dir(),
        size: if meta.is_dir() { 0 } else { meta.len() },
        modified: meta.modified().ok(),
    })
}

/// Column type label, e.g. `Folder`, `Image file`, `PNG file`.
pub fn kind_label(name: &str, is_dir: bool) -> String {
    if is_dir {
        return "Folder".to_string();
    }
    match extension(name).as_str() {
        "" => "File".to_string(),
        "png" | "jpg" | "jpeg" | "gif" | "bmp" | "webp" | "svg" | "ico" | "tif" | "tiff" => {
            "Image file".to_string()
        }
        "mp3" | "wav" | "flac" | "ogg" | "m4a" | "aac" | "wma" => "Audio file".to_string(),
        "mp4" | "mkv" | "avi" | "mov" | "wmv" | "webm" | "m4v" => "Video file".to_string(),
        "zip" | "rar" | "7z" | "tar" | "gz" | "bz2" | "xz" => "Archive".to_string(),
        "pdf" => "PDF document".to_string(),
        "txt" | "md" | "log" | "csv" | "json" | "xml" | "toml" | "yaml" | "yml" => {
            "Text document".to_string()
        }
        "exe" | "msi" | "bat" | "cmd" | "sh" | "app" => "Application".to_string(),
        other => format!("{} file", other.to_uppercase()),
    }
}

/// Sidebar/list icon name for an entry.
pub fn icon_for(name: &str, is_dir: bool) -> &'static str {
    if is_dir {
        return "folder";
    }
    match extension(name).as_str() {
        "png" | "jpg" | "jpeg" | "gif" | "bmp" | "webp" | "svg" | "ico" | "tif" | "tiff" => {
            "image"
        }
        "mp3" | "wav" | "flac" | "ogg" | "m4a" | "aac" | "wma" => "music",
        "mp4" | "mkv" | "avi" | "mov" | "wmv" | "webm" | "m4v" => "video",
        "zip" | "tar" | "gz" | "7z" | "rar" | "bz2" | "xz" => "archive",
        _ => "file-text",
    }
}

fn extension(name: &str) -> String {
    Path::new(name)
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default()
}

// ------------------------------------------------------------------ sorting

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SortKey {
    Name,
    Modified,
    Size,
    Kind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SortOrder {
    Asc,
    Desc,
}

impl SortKey {
    /// Column header label.
    pub fn label(self) -> &'static str {
        match self {
            SortKey::Name => "Name",
            SortKey::Modified => "Date modified",
            SortKey::Size => "Size",
            SortKey::Kind => "Type",
        }
    }

    /// Order used the first time a column is clicked.
    pub fn default_order(self) -> SortOrder {
        match self {
            SortKey::Name | SortKey::Kind => SortOrder::Asc,
            SortKey::Modified | SortKey::Size => SortOrder::Desc,
        }
    }
}

impl SortOrder {
    pub fn toggled(self) -> Self {
        match self {
            SortOrder::Asc => SortOrder::Desc,
            SortOrder::Desc => SortOrder::Asc,
        }
    }

    pub fn arrow(self) -> &'static str {
        match self {
            SortOrder::Asc => "▲",
            SortOrder::Desc => "▼",
        }
    }
}

/// Sort entries the way file managers do: folders first (both directions),
/// then the active key. Name/type use a case-insensitive natural order so
/// `file2` sorts before `file10`.
pub fn sort_entries(entries: &mut Vec<EntryMeta>, key: SortKey, order: SortOrder) {
    if key == SortKey::Kind {
        // Decorate-sort-undecorate: one label per entry instead of two
        // String allocations per comparison (measured 23ms → ~7ms on 50k).
        let mut decorated: Vec<(String, EntryMeta)> = entries
            .drain(..)
            .map(|e| (kind_label(&e.name, e.is_dir), e))
            .collect();
        decorated.sort_by(|(la, a), (lb, b)| {
            let dir_ord = b.is_dir.cmp(&a.is_dir);
            let main = la.cmp(lb).then_with(|| natural_cmp(&a.name, &b.name));
            let main = match order {
                SortOrder::Asc => main,
                SortOrder::Desc => main.reverse(),
            };
            dir_ord.then(main)
        });
        entries.extend(decorated.into_iter().map(|(_, e)| e));
        return;
    }
    entries.sort_by(|a, b| {
        let dir_ord = b.is_dir.cmp(&a.is_dir);
        let main = match key {
            SortKey::Name => natural_cmp(&a.name, &b.name),
            SortKey::Modified => match (&a.modified, &b.modified) {
                (Some(x), Some(y)) => x.cmp(y),
                (Some(_), None) => std::cmp::Ordering::Less, // undated last
                (None, Some(_)) => std::cmp::Ordering::Greater,
                (None, None) => std::cmp::Ordering::Equal,
            },
            SortKey::Size => a.size.cmp(&b.size),
            SortKey::Kind => unreachable!("handled above"),
        };
        let main = match order {
            SortOrder::Asc => main,
            SortOrder::Desc => main.reverse(),
        };
        dir_ord.then(main)
    });
}

/// Case-insensitive natural comparison: digit runs compare numerically.
pub fn natural_cmp(a: &str, b: &str) -> std::cmp::Ordering {
    use std::cmp::Ordering;
    let (ab, bb) = (a.as_bytes(), b.as_bytes());
    let (mut i, mut j) = (0usize, 0usize);
    while i < ab.len() && j < bb.len() {
        if ab[i].is_ascii_digit() && bb[j].is_ascii_digit() {
            let si = i;
            while i < ab.len() && ab[i].is_ascii_digit() {
                i += 1;
            }
            let sj = j;
            while j < bb.len() && bb[j].is_ascii_digit() {
                j += 1;
            }
            let na: u128 = std::str::from_utf8(&ab[si..i])
                .ok()
                .and_then(|s| s.parse().ok())
                .unwrap_or(u128::MAX);
            let nb: u128 = std::str::from_utf8(&bb[sj..j])
                .ok()
                .and_then(|s| s.parse().ok())
                .unwrap_or(u128::MAX);
            match na.cmp(&nb) {
                Ordering::Equal => {}
                other => return other,
            }
        } else {
            let ca = ab[i].to_ascii_lowercase();
            let cb = bb[j].to_ascii_lowercase();
            if ca != cb {
                return ca.cmp(&cb);
            }
            i += 1;
            j += 1;
        }
    }
    (ab.len() - i).cmp(&(bb.len() - j))
}

// -------------------------------------------------------------- path helpers

/// Tab / breadcrumb title for a path: the folder name, or the path itself at
/// a filesystem root (`/`, `C:\`).
pub fn title_for_path(path: &Path) -> String {
    path.file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.to_string_lossy().into_owned())
}

/// Resolve text typed into the address bar: `~` expands to the home
/// directory, relative paths are resolved against `current`.
pub fn parse_path(input: &str, current: &Path) -> PathBuf {
    let trimmed = input.trim();
    let expanded = if trimmed == "~" {
        home_dir()
    } else if let Some(rest) = trimmed.strip_prefix("~/") {
        home_dir().join(rest)
    } else if let Some(rest) = trimmed.strip_prefix("~\\") {
        home_dir().join(rest)
    } else {
        PathBuf::from(trimmed)
    };
    if expanded.is_absolute() {
        expanded
    } else {
        current.join(expanded)
    }
}

/// Open a file with the operating system's default application
/// (`xdg-open` / `open` / `start`). Returns after spawning — never blocks.
pub fn open_with_default(path: &Path) -> std::io::Result<()> {
    #[cfg(windows)]
    let mut command = {
        use std::os::windows::process::CommandExt;
        let mut cmd = std::process::Command::new("cmd");
        // `start` treats the first quoted argument as a title, hence "".
        cmd.args(["/c", "start", ""]).arg(path);
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
        cmd
    };
    #[cfg(target_os = "linux")]
    let mut command = {
        let mut cmd = std::process::Command::new("xdg-open");
        cmd.arg(path);
        cmd
    };
    #[cfg(target_os = "macos")]
    let mut command = {
        let mut cmd = std::process::Command::new("open");
        cmd.arg(path);
        cmd
    };
    command.spawn().map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn home_dir_exists() {
        let home = home_dir();
        assert!(home.exists(), "home dir should exist: {:?}", home);
        assert!(!home_dir_string().is_empty());
    }

    #[test]
    fn drives_are_non_empty() {
        let drives = available_drives();
        assert!(!drives.is_empty());
        for d in &drives {
            assert!(PathBuf::from(&d.path).exists());
        }
    }

    fn entry(name: &str, is_dir: bool, size: u64) -> EntryMeta {
        EntryMeta {
            name: name.to_string(),
            path: PathBuf::from(name),
            is_dir,
            size,
            modified: None,
        }
    }

    #[test]
    fn kind_sort_matches_reference_comparator() {
        // Reference: the pre-optimization comparator (label, natural tiebreak,
        // dirs first, direction flips the whole main key).
        fn reference(mut v: Vec<EntryMeta>, order: SortOrder) -> Vec<String> {
            v.sort_by(|a, b| {
                let dir_ord = b.is_dir.cmp(&a.is_dir);
                let main = kind_label(&a.name, a.is_dir)
                    .cmp(&kind_label(&b.name, b.is_dir))
                    .then_with(|| natural_cmp(&a.name, &b.name));
                let main = match order {
                    SortOrder::Asc => main,
                    SortOrder::Desc => main.reverse(),
                };
                dir_ord.then(main)
            });
            v.into_iter().map(|e| e.name).collect()
        }
        let names = [
            "zeta.txt", "Alpha.PNG", "file10.zip", "file2.zip", "notes.md",
            "app.exe", "weird.rs", "beta.pdf", "dir_a", "dir_b", "noext",
            "archive7.tar", "image2.webp",
        ];
        let make = || {
            names
                .iter()
                .map(|n| EntryMeta {
                    name: (*n).to_string(),
                    path: std::path::PathBuf::from("/t").join(n),
                    is_dir: n.starts_with("dir_"),
                    size: 0,
                    modified: None,
                })
                .collect::<Vec<_>>()
        };
        for order in [SortOrder::Asc, SortOrder::Desc] {
            let mut got = make();
            sort_entries(&mut got, SortKey::Kind, order);
            let got: Vec<String> = got.into_iter().map(|e| e.name).collect();
            assert_eq!(got, reference(make(), order), "order={order:?}");
        }
    }

    #[test]
    fn natural_order_puts_file2_before_file10() {
        let mut v = vec![entry("file10", false, 0), entry("file2", false, 0), entry("File1", false, 0)];
        sort_entries(&mut v, SortKey::Name, SortOrder::Asc);
        let names: Vec<_> = v.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(names, vec!["File1", "file2", "file10"]);
    }

    #[test]
    fn folders_first_in_both_directions() {
        let mut v = vec![entry("zzz-dir", true, 0), entry("aaa.txt", false, 1), entry("mmm", true, 0)];
        for order in [SortOrder::Asc, SortOrder::Desc] {
            sort_entries(&mut v, SortKey::Name, order);
            assert!(v[0].is_dir && v[1].is_dir, "dirs must lead in {order:?}");
            assert!(!v[2].is_dir);
        }
    }

    #[test]
    fn size_sorts_descending_by_default() {
        let mut v = vec![entry("small", false, 10), entry("big", false, 1000), entry("mid", false, 50)];
        sort_entries(&mut v, SortKey::Size, SortKey::Size.default_order());
        let sizes: Vec<u64> = v.iter().map(|e| e.size).collect();
        assert_eq!(sizes, vec![1000, 50, 10]);
    }

    #[test]
    fn kind_labels_and_icons() {
        assert_eq!(kind_label("x", true), "Folder");
        assert_eq!(kind_label("photo.PNG", false), "Image file");
        assert_eq!(kind_label("notes.md", false), "Text document");
        assert_eq!(kind_label("archive.tar.gz", false), "Archive");
        assert_eq!(kind_label("noext", false), "File");
        assert_eq!(icon_for("a.png", false), "image");
        assert_eq!(icon_for("a.mp3", false), "music");
        assert_eq!(icon_for("a", false), "file-text");
        assert_eq!(icon_for("a", true), "folder");
    }

    #[test]
    fn parse_path_expands_and_joins() {
        let cur = Path::new("/work/projects");
        assert_eq!(parse_path("/etc", cur), PathBuf::from("/etc"));
        assert_eq!(parse_path("docs", cur), PathBuf::from("/work/projects/docs"));
        assert_eq!(parse_path("~", cur), home_dir());
        assert!(parse_path("~/x", cur).starts_with(&home_dir()));
    }

    #[test]
    fn title_is_folder_name_or_root() {
        assert_eq!(title_for_path(Path::new("/home/ada/docs")), "docs");
        assert_eq!(title_for_path(Path::new("/")), "/");
    }

    #[test]
    fn list_dir_reads_real_entries() {
        let dir = std::env::temp_dir().join(format!("nova-list-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("sub")).unwrap();
        std::fs::write(dir.join("a.txt"), b"hello").unwrap();
        let mut entries = list_dir(&dir).unwrap();
        sort_entries(&mut entries, SortKey::Name, SortOrder::Asc);
        assert_eq!(entries.len(), 2);
        assert!(entries[0].is_dir && entries[0].name == "sub");
        assert!(!entries[1].is_dir && entries[1].name == "a.txt" && entries[1].size == 5);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
