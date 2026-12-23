//! Archive browsing and extraction (Phase 6 — ZIP first; 7z/TAR later).
//!
//! Archives are opened read-only and extracted to explicit destinations —
//! never in place over existing files (existing files are skipped and
//! counted, matching the "never silently overwrite" invariant).
//!
//! **Zip-slip safety**: every member path is normalized to forward
//! slashes with no leading slash, and any member whose components
//! escape the destination (`..`, absolute) is rejected at both list and
//! extract time.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

/// One member of an archive (file or folder).
#[derive(Debug, Clone, PartialEq)]
pub struct ArchiveEntry {
    /// Full member path, forward slashes, no leading slash
    /// (e.g. `src/lib/main.rs`).
    pub path: String,
    /// Last path component (display name).
    pub name: String,
    pub is_dir: bool,
    /// Uncompressed size.
    pub size: u64,
    pub modified: Option<SystemTime>,
}

/// Result of an extract run.
#[derive(Debug, Default, PartialEq)]
pub struct ExtractReport {
    pub extracted: usize,
    /// Members that already existed at the destination (never overwritten).
    pub skipped: usize,
    pub failed: usize,
}

/// True when the path looks like an archive NOVA can open.
pub fn is_archive(path: &Path) -> bool {
    path.extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("zip"))
}

/// Normalize a raw member name: backslashes to slashes, strip the
/// leading slash, reject absolute paths and `..` escapes.
pub fn normalize_member(raw: &str) -> Option<String> {
    let unified = raw.replace('\\', "/");
    let trimmed = unified.trim_start_matches('/');
    if trimmed.is_empty() || trimmed.ends_with('/') && trimmed.trim_end_matches('/').is_empty() {
        return None;
    }
    let mut clean = Vec::new();
    for comp in trimmed.split('/') {
        if comp.is_empty() || comp == "." {
            continue;
        }
        if comp == ".." {
            return None; // zip-slip attempt
        }
        clean.push(comp);
    }
    if clean.is_empty() {
        return None;
    }
    Some(clean.join("/"))
}

/// List the contents of a ZIP archive (metadata only — nothing is
/// decompressed while listing).
pub fn list_zip(path: &Path) -> anyhow::Result<Vec<ArchiveEntry>> {
    let file = std::fs::File::open(path)?;
    let archive = zip::ZipArchive::new(file)?;
    let mut out = Vec::with_capacity(archive.len());
    for i in 0..archive.len() {
        let Ok(entry) = archive.by_index_data(i) else {
            continue;
        };
        let Ok(raw_name) = entry.name() else {
            continue;
        };
        let Some(member) = normalize_member(&raw_name) else {
            continue; // unsafe or empty path — never surfaced
        };
        let is_dir = entry.is_dir() || raw_name.ends_with('/');
        let name = member
            .rsplit('/')
            .next()
            .unwrap_or(&member)
            .to_string();
        out.push(ArchiveEntry {
            path: member,
            name: if is_dir && name.is_empty() {
                raw_name.to_string()
            } else {
                name
            },
            is_dir,
            size: entry.size(),
            modified: entry.last_modified().and_then(dos_to_system),
        });
    }

    // Folders that only exist implicitly (no trailing-slash entry) still
    // need rows so their children are reachable in the UI.
    let mut known: std::collections::BTreeSet<String> =
        out.iter().map(|e| e.path.clone()).collect();
    let mut missing: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
    for entry in &out {
        let mut cursor = std::path::Path::new(&entry.path);
        while let Some(parent) = cursor.parent() {
            let text = parent.to_string_lossy().to_string();
            if text.is_empty() || text == "." {
                break;
            }
            if !known.contains(&text) {
                missing.insert(text.clone());
            }
            cursor = parent;
        }
    }
    for path in missing {
        if known.insert(path.clone()) {
            let name = std::path::Path::new(&path)
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_else(|| path.clone());
            out.push(ArchiveEntry {
                path,
                name,
                is_dir: true,
                size: 0,
                modified: None,
            });
        }
    }
    out.sort_by(|a, b| {
        b.is_dir
            .cmp(&a.is_dir)
            .then_with(|| a.path.to_lowercase().cmp(&b.path.to_lowercase()))
    });
    Ok(out)
}

/// Extract `members` (or every member when empty) into `dest`.
/// Existing destinations are skipped, never overwritten.
pub fn extract_zip(
    archive_path: &Path,
    members: &[String],
    dest: &Path,
) -> anyhow::Result<ExtractReport> {
    std::fs::create_dir_all(dest)?;
    let dest_clean = dest.to_path_buf();
    let file = std::fs::File::open(archive_path)?;
    let mut archive = zip::ZipArchive::new(file)?;
    let mut report = ExtractReport::default();

    for i in 0..archive.len() {
        let Ok(mut entry) = archive.by_index(i) else {
            report.failed += 1;
            continue;
        };
        let Ok(raw_name) = entry.name() else {
            report.failed += 1;
            continue;
        };
        let Some(member) = normalize_member(&raw_name) else {
            continue; // unsafe path — silently ignored (never extracted)
        };
        if !members.is_empty() && !members.iter().any(|m| *m == member) {
            continue;
        }
        let target = dest_clean.join(&member);
        // Belt and braces: the joined path must stay under dest.
        if !target.starts_with(&dest_clean) {
            report.failed += 1;
            continue;
        }
        if entry.is_dir() || raw_name.ends_with('/') {
            if let Err(_) = std::fs::create_dir_all(&target) {
                report.failed += 1;
            }
            continue;
        }
        if target.exists() {
            report.skipped += 1;
            continue;
        }
        if let Some(parent) = target.parent() {
            if let Err(_) = std::fs::create_dir_all(parent) {
                report.failed += 1;
                continue;
            }
        }
        let mut out = match std::fs::File::create(&target) {
            Ok(f) => f,
            Err(_) => {
                report.failed += 1;
                continue;
            }
        };
        match std::io::copy(&mut entry, &mut out) {
            Ok(_) => report.extracted += 1,
            Err(_) => {
                let _ = std::fs::remove_file(&target); // no partial files
                report.failed += 1;
            }
        }
    }
    Ok(report)
}

/// Extract a single member to a fresh temp folder (used to preview or
/// open a file that lives inside an archive). Returns the extracted path.
pub fn extract_member_to_temp(archive_path: &Path, member: &str) -> anyhow::Result<PathBuf> {
    let safe = normalize_member(member).ok_or_else(|| anyhow::anyhow!("unsafe member path"))?;
    let base = std::env::temp_dir().join(format!(
        "nova-extract-{}-{}",
        std::process::id(),
        unique_stamp()
    ));
    let report = extract_zip(archive_path, &[safe.clone()], &base)?;
    if report.extracted != 1 {
        anyhow::bail!("extraction did not produce the file");
    }
    Ok(base.join(safe))
}

fn unique_stamp() -> u128 {
    std::time::SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0)
}

/// zip `DateTime` (DOS epoch, local-time-ish) → SystemTime.
fn dos_to_system(dt: zip::DateTime) -> Option<SystemTime> {
    let naive = chrono::NaiveDate::from_ymd_opt(dt.year().into(), dt.month().into(), dt.day().into())
        ?.and_hms_opt(dt.hour().into(), dt.minute().into(), dt.second().into())?;
    let secs = naive.and_utc().timestamp();
    if secs < 0 {
        None
    } else {
        Some(UNIX_EPOCH + std::time::Duration::from_secs(secs as u64))
    }
}

/// Create a ZIP from `(member_path, bytes)` pairs — used by tests and
/// the "compress" flows. Compression is DEFLATE.
pub fn write_zip(dest: &Path, files: &[(&str, &[u8])]) -> anyhow::Result<()> {
    let file = std::fs::File::create(dest)?;
    let mut writer = zip::ZipWriter::new(file);
    let opts =
        zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    for (name, bytes) in files {
        writer.start_file(*name, opts)?;
        writer.write_all(bytes)?;
    }
    writer.finish()?;
    Ok(())
}

/// Read one member's bytes back out of an archive (tests / small files).
pub fn read_member(archive_path: &Path, member: &str) -> anyhow::Result<Vec<u8>> {
    let file = std::fs::File::open(archive_path)?;
    let mut archive = zip::ZipArchive::new(file)?;
    let mut buf = Vec::new();
    archive.by_name(member)?.read_to_end(&mut buf)?;
    Ok(buf)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_zip(tag: &str) -> PathBuf {
        std::env::temp_dir().join(format!("nova-zip-{tag}-{}.zip", std::process::id()))
    }

    fn sample_zip(tag: &str) -> PathBuf {
        let path = temp_zip(tag);
        let _ = std::fs::remove_file(&path);
        write_zip(
            &path,
            &[
                ("readme.txt", b"hello archive"),
                ("src/lib.rs", b"fn main() {}"),
                ("src/deep/mod.rs", b"// deep"),
                ("assets/", b""), // explicit dir entry
            ],
        )
        .unwrap();
        path
    }

    #[test]
    fn normalize_rejects_zip_slip() {
        assert_eq!(normalize_member("a/b.txt").as_deref(), Some("a/b.txt"));
        assert_eq!(normalize_member("/etc/passwd").as_deref(), Some("etc/passwd"));
        assert_eq!(normalize_member("a\\b.txt").as_deref(), Some("a/b.txt"));
        assert_eq!(normalize_member("../evil.txt"), None);
        assert_eq!(normalize_member("a/../../evil.txt"), None);
        assert_eq!(normalize_member(""), None);
        assert_eq!(normalize_member("./"), None);
    }

    #[test]
    fn list_zip_reports_members() {
        let zip = sample_zip("list");
        let entries = list_zip(&zip).unwrap();
        let paths: Vec<&str> = entries.iter().map(|e| e.path.as_str()).collect();
        assert!(paths.contains(&"readme.txt"));
        assert!(paths.contains(&"src/lib.rs"));
        assert!(paths.contains(&"src/deep/mod.rs"));
        let readme = entries.iter().find(|e| e.path == "readme.txt").unwrap();
        assert!(!readme.is_dir);
        assert_eq!(readme.size, 13);
        assert_eq!(readme.name, "readme.txt");
        let src = entries.iter().find(|e| e.path == "src").unwrap();
        assert!(src.is_dir, "parent folders appear as dir entries");
        let _ = std::fs::remove_file(&zip);
    }

    #[test]
    fn extract_writes_files_and_skips_existing() {
        let zip = sample_zip("extract");
        let dest = std::env::temp_dir().join(format!("nova-xdest-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dest);

        let report = extract_zip(&zip, &[], &dest).unwrap();
        assert!(report.extracted >= 3, "files extracted: {report:?}");
        assert_eq!(report.failed, 0);
        assert_eq!(
            std::fs::read(dest.join("readme.txt")).unwrap(),
            b"hello archive"
        );
        assert!(dest.join("src/deep/mod.rs").exists());

        // Second run: everything exists → skipped, nothing overwritten.
        std::fs::write(dest.join("readme.txt"), b"mine").unwrap();
        let report2 = extract_zip(&zip, &["readme.txt".into()], &dest).unwrap();
        assert_eq!(report2.extracted, 0);
        assert_eq!(report2.skipped, 1);
        assert_eq!(std::fs::read(dest.join("readme.txt")).unwrap(), b"mine");
        let _ = std::fs::remove_dir_all(&dest);
        let _ = std::fs::remove_file(&zip);
    }

    #[test]
    fn extract_selected_subset_only() {
        let zip = sample_zip("subset");
        let dest = std::env::temp_dir().join(format!("nova-xsub-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dest);
        let report = extract_zip(&zip, &["src/lib.rs".into()], &dest).unwrap();
        assert_eq!(report.extracted, 1);
        assert!(dest.join("src/lib.rs").exists());
        assert!(!dest.join("readme.txt").exists());
        let _ = std::fs::remove_dir_all(&dest);
        let _ = std::fs::remove_file(&zip);
    }

    #[test]
    fn extract_member_to_temp_round_trip() {
        let zip = sample_zip("temp");
        let got = extract_member_to_temp(&zip, "readme.txt").unwrap();
        assert_eq!(std::fs::read(&got).unwrap(), b"hello archive");
        // cleanup of the temp folder
        if let Some(parent) = got.parent() {
            let _ = std::fs::remove_dir_all(parent);
        }
        let _ = std::fs::remove_file(&zip);
        assert!(extract_member_to_temp(&zip, "../evil").is_err());
    }

    #[test]
    fn read_member_and_is_archive() {
        let zip = sample_zip("read");
        assert!(is_archive(&zip));
        assert!(!is_archive(Path::new("/x/y.txt")));
        assert_eq!(read_member(&zip, "src/lib.rs").unwrap(), b"fn main() {}");
        let _ = std::fs::remove_file(&zip);
    }
}
