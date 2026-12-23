//! Windows shortcut (`.lnk`) creation and target resolution (Phase 6).
//!
//! NOVA writes a minimal but spec-valid Shell Link: the 76-byte header
//! plus a version-1 [`LinkInfo`] block carrying the local base path in
//! both ANSI and UTF-16, so any target path round-trips. `parse_target`
//! reads back exactly what `build_lnk` writes (unit-tested both ways);
//! `cfg(windows)` open-path integration resolves `.lnk` files with it.

use std::path::{Path, PathBuf};

/// CLSID_ShellLink: 00021401-0000-0000-C000-000000000046 (little endian).
const LINK_CLSID: [u8; 16] = [
    0x01, 0x14, 0x02, 0x00, 0x00, 0x00, 0x00, 0x00, 0xC0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x46,
];
const HEADER_SIZE: u32 = 0x4C;
/// LinkFlags: HasLinkInfo.
const FLAG_HAS_LINK_INFO: u32 = 0x0000_0002;
/// LinkInfoFlags: VolumeIDAndLocalBasePath.
const INFO_FLAG_LOCAL_PATH: u32 = 0x0000_0001;
/// LinkInfoHeaderSize for version 1 (MS-SHLLINK: through
/// LocalBasePathOffsetUnicode). CommonPathSuffixOffsetUnicode sits right
/// after the 28-byte header, before VolumeID.
const INFO_HEADER_V1: u32 = 0x1C;

/// Build the `.lnk` bytes for `target` (version-1 LinkInfo with the
/// local base path in ANSI and UTF-16; no StringData section).
pub fn build_lnk(target: &Path) -> Vec<u8> {
    let target_str = target.to_string_lossy();

    // UTF-16LE payloads (with NUL).
    let path_u16: Vec<u16> = target_str.encode_utf16().chain(std::iter::once(0)).collect();
    let suffix_u16: Vec<u16> = std::iter::once(0).collect();
    let path_ansi = to_ansi(&target_str);
    let suffix_ansi = vec![0u8];

    // ---- LinkInfo block -------------------------------------------------
    // Layout: header(v1) | VolumeID | LocalBasePath | CommonPathSuffix |
    //         LocalBasePath(utf16) | CommonPathSuffix(utf16)
    // Physical block: 28-byte header + the suffix-Unicode offset field.
    let header_size = INFO_HEADER_V1 as usize + 4;
    let volume_id_size = 16 + 1; // fixed fields + empty label with NUL
    let volume_off = header_size;
    let path_off = volume_off + volume_id_size;
    let suffix_off = path_off + path_ansi.len();
    let path_u16_off = suffix_off + suffix_ansi.len();
    let suffix_u16_off = path_u16_off + path_u16.len() * 2;
    let info_size = suffix_u16_off + suffix_u16.len() * 2;

    let mut info = Vec::with_capacity(info_size);
    info.extend_from_slice(&(info_size as u32).to_le_bytes()); // LinkInfoSize
    info.extend_from_slice(&INFO_HEADER_V1.to_le_bytes()); // LinkInfoHeaderSize
    info.extend_from_slice(&INFO_FLAG_LOCAL_PATH.to_le_bytes()); // LinkInfoFlags
    info.extend_from_slice(&(volume_off as u32).to_le_bytes()); // VolumeIDOffset
    info.extend_from_slice(&(path_off as u32).to_le_bytes()); // LocalBasePathOffset
    info.extend_from_slice(&(suffix_off as u32).to_le_bytes()); // CommonPathSuffixOffset
    info.extend_from_slice(&(path_u16_off as u32).to_le_bytes()); // LocalBasePathOffsetUnicode
    info.extend_from_slice(&(suffix_u16_off as u32).to_le_bytes()); // CommonPathSuffixOffsetUnicode
    debug_assert_eq!(info.len(), header_size);

    // VolumeID: size, drive type, serial, label offset, empty label.
    info.extend_from_slice(&(volume_id_size as u32).to_le_bytes());
    info.extend_from_slice(&0u32.to_le_bytes()); // DriveType (unknown)
    info.extend_from_slice(&0u32.to_le_bytes()); // SerialNumber
    info.extend_from_slice(&0x10u32.to_le_bytes()); // VolumeLabelOffset
    info.push(0); // empty label

    info.extend_from_slice(&path_ansi);
    info.extend_from_slice(&suffix_ansi);
    for unit in path_u16.iter().chain(suffix_u16.iter()) {
        info.extend_from_slice(&unit.to_le_bytes());
    }
    debug_assert_eq!(info.len(), info_size);

    // ---- 76-byte header -------------------------------------------------
    let mut out = Vec::with_capacity(HEADER_SIZE as usize + info_size);
    out.extend_from_slice(&HEADER_SIZE.to_le_bytes());
    out.extend_from_slice(&LINK_CLSID);
    out.extend_from_slice(&FLAG_HAS_LINK_INFO.to_le_bytes()); // LinkFlags
    out.extend_from_slice(&0u32.to_le_bytes()); // FileAttributes
    out.extend_from_slice(&0u64.to_le_bytes()); // CreationTime
    out.extend_from_slice(&0u64.to_le_bytes()); // AccessTime
    out.extend_from_slice(&0u64.to_le_bytes()); // WriteTime
    out.extend_from_slice(&0u32.to_le_bytes()); // FileSize
    out.extend_from_slice(&0i32.to_le_bytes()); // IconIndex
    out.extend_from_slice(&1u32.to_le_bytes()); // ShowCommand = SW_SHOWNORMAL
    out.extend_from_slice(&0u16.to_le_bytes()); // HotKey
    out.extend_from_slice(&0u16.to_le_bytes()); // Reserved1
    out.extend_from_slice(&0u32.to_le_bytes()); // Reserved2
    out.extend_from_slice(&0u32.to_le_bytes()); // Reserved3
    debug_assert_eq!(out.len(), HEADER_SIZE as usize);

    out.extend_from_slice(&info);
    out
}

/// Resolve the target path out of `.lnk` bytes written by [`build_lnk`].
/// Returns None for anything that is not a recognizable Shell Link.
pub fn parse_target(bytes: &[u8]) -> Option<PathBuf> {
    if bytes.len() < 0x4C {
        return None;
    }
    let header_size = u32::from_le_bytes(bytes[0..4].try_into().ok()?);
    if header_size != HEADER_SIZE || bytes[4..20] != LINK_CLSID {
        return None;
    }
    let flags = u32::from_le_bytes(bytes[0x14..0x18].try_into().ok()?);
    if flags & FLAG_HAS_LINK_INFO == 0 {
        return None;
    }
    let info_start = HEADER_SIZE as usize;
    let info_size = u32::from_le_bytes(bytes[info_start..info_start + 4].try_into().ok()?) as usize;
    let info = bytes.get(info_start..info_start + info_size)?;
    let info_header = u32::from_le_bytes(info[4..8].try_into().ok()?) as usize;
    if info_header < 0x1C || info.len() < info_header {
        return None;
    }
    let info_flags = u32::from_le_bytes(info[8..12].try_into().ok()?);
    if info_flags & INFO_FLAG_LOCAL_PATH == 0 {
        return None;
    }
    let read_u32 = |at: usize| -> Option<usize> {
        if at + 4 > info.len() {
            return None;
        }
        Some(u32::from_le_bytes(info[at..at + 4].try_into().ok()?) as usize)
    };
    let path_u16_off = read_u32(0x18)?; // LocalBasePathOffsetUnicode
    // Prefer the UTF-16 path; fall back to ANSI (offset 0x10).
    if path_u16_off > 0 && path_u16_off < info.len() {
        let tail = &info[path_u16_off..];
        let units: Vec<u16> = tail
            .chunks_exact(2)
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .take_while(|u| *u != 0)
            .collect();
        if !units.is_empty() {
            return Some(PathBuf::from(String::from_utf16_lossy(&units)));
        }
    }
    let ansi_off = read_u32(0x10)?;
    let tail = info.get(ansi_off..)?;
    let end = tail.iter().position(|b| *b == 0)?;
    let path = String::from_utf8_lossy(&tail[..end]).into_owned();
    if path.is_empty() {
        None
    } else {
        Some(PathBuf::from(path))
    }
}

/// Create `<target name>.lnk` next to `target` (or in `dest_dir`),
/// following the Windows naming rules: `foo.txt` → `foo.txt.lnk`, and
/// when that exists `foo - Shortcut.lnk`. Returns the created path.
pub fn create_shortcut(target: &Path, dest_dir: &Path) -> std::io::Result<PathBuf> {
    let base = target
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "shortcut".to_string());
    let stem = target
        .file_stem()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| base.clone());

    let mut candidate = dest_dir.join(format!("{base}.lnk"));
    if candidate.exists() {
        candidate = dest_dir.join(format!("{stem} - Shortcut.lnk"));
        let mut n = 2;
        while candidate.exists() {
            candidate = dest_dir.join(format!("{stem} - Shortcut ({n}).lnk"));
            n += 1;
        }
    }
    std::fs::write(&candidate, build_lnk(target))?;
    Ok(candidate)
}

/// Lossy ANSI (Windows-1252-ish) encoding: ASCII passes through, other
/// bytes become `?` — the UTF-16 path in the link stays authoritative.
fn to_ansi(s: &str) -> Vec<u8> {
    let mut out: Vec<u8> = s.chars().map(|c| if c.is_ascii() { c as u8 } else { b'?' }).collect();
    out.push(0);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_ascii_target() {
        let target = Path::new("C:\\Users\\nova\\Documents\\report.pdf");
        let bytes = build_lnk(target);
        assert!(bytes.len() > 0x4C);
        assert_eq!(parse_target(&bytes), Some(target.to_path_buf()));
    }

    #[test]
    fn round_trip_unicode_target() {
        let target = Path::new("/home/user/Ünïcødé/文件.txt");
        let bytes = build_lnk(target);
        assert_eq!(parse_target(&bytes), Some(target.to_path_buf()));
    }

    #[test]
    fn rejects_non_lnk_bytes() {
        assert_eq!(parse_target(b"hello"), None);
        assert_eq!(parse_target(&[0u8; 200]), None); // wrong CLSID
        let mut bytes = build_lnk(Path::new("/a/b"));
        bytes[0x14] &= !0x02; // clear HasLinkInfo
        assert_eq!(parse_target(&bytes), None);
    }

    #[test]
    fn create_shortcut_names_like_windows() {
        let dir = std::env::temp_dir().join(format!("nova-lnk-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let target = dir.join("notes.txt");
        std::fs::write(&target, b"x").unwrap();

        let first = create_shortcut(&target, &dir).unwrap();
        assert_eq!(first.file_name().unwrap().to_string_lossy(), "notes.txt.lnk");
        let bytes = std::fs::read(&first).unwrap();
        assert_eq!(parse_target(&bytes), Some(target.clone()));

        let second = create_shortcut(&target, &dir).unwrap();
        assert_eq!(
            second.file_name().unwrap().to_string_lossy(),
            "notes - Shortcut.lnk"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
