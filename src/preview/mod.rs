//! Preview panel: real content for images, plain text/source, folders and
//! metadata for everything else. Files are never executed to preview them.
//!
//! All reads are size-capped and meant to run on a background thread; the
//! UI layer (`ui::preview`) renders whatever `load` returns.

#![allow(dead_code)] // Wired into the UI in Phase 4.

use gpui::{Image, ImageFormat};
use std::path::Path;
use std::sync::Arc;
use std::time::SystemTime;

/// Hard cap for image bytes read into memory (the GPU decoder gets the
/// whole file, so huge photos are refused rather than freezing the UI).
pub const MAX_IMAGE_BYTES: u64 = 64 * 1024 * 1024;
/// Text/source files larger than this show a head with a truncation note.
pub const MAX_TEXT_BYTES: u64 = 512 * 1024;
/// Bytes sniffed for magic numbers and text detection.
const SNIFF: usize = 8192;

/// What the preview panel shows for the current selection.
#[derive(Debug, Clone, PartialEq)]
pub enum PreviewContent {
    /// Nothing selected yet.
    None,
    /// A raster image, decoded by GPUI from the original bytes. The bytes
    /// live behind an `Arc` so re-renders never copy them.
    Image(Arc<Image>),
    /// UTF-8 text / source code (may be a truncated head of a big file).
    Text {
        text: String,
        truncated: bool,
    },
    /// Structured facts: folders, binaries, unknown types.
    Meta {
        is_dir: bool,
        name: String,
        path: String,
        kind: String,
        size: u64,
        modified: Option<SystemTime>,
        /// Number of child entries for folders (None for files).
        items: Option<usize>,
        /// Extra note, e.g. "binary file — no text preview".
        note: Option<String>,
    },
    /// The file could not be read.
    Error(String),
}

/// Sniff a raster image format from leading bytes; `None` when the bytes
/// are not a known image.
pub fn sniff_image(head: &[u8]) -> Option<ImageFormat> {
    if head.starts_with(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]) {
        return Some(ImageFormat::Png);
    }
    if head.starts_with(&[0xFF, 0xD8, 0xFF]) {
        return Some(ImageFormat::Jpeg);
    }
    if head.starts_with(b"GIF87a") || head.starts_with(b"GIF89a") {
        return Some(ImageFormat::Gif);
    }
    if head.len() >= 12 && &head[0..4] == b"RIFF" && &head[8..12] == b"WEBP" {
        return Some(ImageFormat::Webp);
    }
    if head.starts_with(b"BM") {
        return Some(ImageFormat::Bmp);
    }
    if head.starts_with(&[0x49, 0x49, 0x2A, 0x00]) || head.starts_with(&[0x4D, 0x4D, 0x00, 0x2A]) {
        return Some(ImageFormat::Tiff);
    }
    if head.starts_with(&[0x00, 0x00, 0x01, 0x00]) {
        return Some(ImageFormat::Ico);
    }
    None
}

/// True when the bytes look like UTF-8 text (no NULs, decodes cleanly).
pub fn looks_like_text(head: &[u8]) -> bool {
    if head.contains(&0) {
        return false;
    }
    match std::str::from_utf8(head) {
        Ok(_) => true,
        // Allow a cut-off multi-byte character at the very end of the sniff
        // window: re-decode without the last up-to-3 bytes.
        Err(err) if err.valid_up_to() + 3 >= head.len() => {
            std::str::from_utf8(&head[..err.valid_up_to()]).is_ok()
        }
        Err(_) => false,
    }
}

/// Load preview content for `path`. Synchronous and side-effecting — call
/// it from a background executor.
pub fn load(path: &Path) -> PreviewContent {
    let meta = match std::fs::metadata(path) {
        Ok(m) => m,
        Err(err) => return PreviewContent::Error(err.to_string()),
    };
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.display().to_string());
    let kind = crate::filesystem::kind_label(&name, meta.is_dir());
    let modified = meta.modified().ok();

    if meta.is_dir() {
        let items = std::fs::read_dir(path).map(|rd| rd.count()).ok();
        return PreviewContent::Meta {
            is_dir: true,
            name,
            path: path.display().to_string(),
            kind,
            size: meta.len(),
            modified,
            items,
            note: None,
        };
    }

    let size = meta.len();
    if size > MAX_IMAGE_BYTES {
        return PreviewContent::Meta {
            is_dir: false,
            name,
            path: path.display().to_string(),
            kind,
            size,
            modified,
            items: None,
            note: Some("File too large to preview".into()),
        };
    }

    // Read a sniff window first so tiny files cost one read.
    let head_len = (size as usize).min(SNIFF);
    let head = match read_slice(path, 0, head_len) {
        Ok(bytes) => bytes,
        Err(err) => return PreviewContent::Error(err.to_string()),
    };

    if let Some(format) = sniff_image(&head) {
        // Small images: reuse the sniffed bytes. Bigger ones: full read.
        let bytes = if size <= head_len as u64 {
            head
        } else {
            match read_slice(path, 0, size as usize) {
                Ok(b) => b,
                Err(err) => return PreviewContent::Error(err.to_string()),
            }
        };
        return PreviewContent::Image(Arc::new(Image::from_bytes(format, bytes)));
    }

    if looks_like_text(&head) {
        let cap = MAX_TEXT_BYTES as usize;
        let read_len = (size as usize).min(cap + 1);
        let bytes = match read_slice(path, 0, read_len) {
            Ok(b) => b,
            Err(err) => return PreviewContent::Error(err.to_string()),
        };
        let truncated = bytes.len() > cap;
        let bytes = if truncated { bytes[..cap].to_vec() } else { bytes };
        let mut text = String::from_utf8_lossy(&bytes).into_owned();
        if truncated {
            // Don't leave a half-written multi-byte character at the cut.
            while !text.is_char_boundary(text.len()) {
                text.pop();
            }
        }
        return PreviewContent::Text { text, truncated };
    }

    PreviewContent::Meta {
        is_dir: false,
        name,
        path: path.display().to_string(),
        kind,
        size,
        modified,
        items: None,
        note: Some("Binary file — no text preview".into()),
    }
}

fn read_slice(path: &Path, offset: u64, len: usize) -> std::io::Result<Vec<u8>> {
    use std::io::{Read, Seek, SeekFrom};
    let mut file = std::fs::File::open(path)?;
    file.seek(SeekFrom::Start(offset))?;
    let mut buf = vec![0u8; len];
    let mut read = 0;
    while read < len {
        match file.read(&mut buf[read..])? {
            0 => break,
            n => read += n,
        }
    }
    buf.truncate(read);
    Ok(buf)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn scratch(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("nova-preview-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        dir.join(name)
    }

    #[test]
    fn sniffs_common_image_formats() {
        assert_eq!(
            sniff_image(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, 0, 0]),
            Some(ImageFormat::Png)
        );
        assert_eq!(
            sniff_image(&[0xFF, 0xD8, 0xFF, 0xE0, 0, 0]),
            Some(ImageFormat::Jpeg)
        );
        assert_eq!(sniff_image(b"GIF89a...."), Some(ImageFormat::Gif));
        assert_eq!(
            sniff_image(b"RIFF\x00\x00\x00\x00WEBPVP8 "),
            Some(ImageFormat::Webp)
        );
        assert_eq!(sniff_image(b"BM\x00\x00"), Some(ImageFormat::Bmp));
        assert_eq!(sniff_image(b"not an image"), None);
        assert_eq!(sniff_image(b""), None);
    }

    #[test]
    fn text_detection_rejects_nuls_and_bad_utf8() {
        assert!(looks_like_text(b"hello world\n"));
        assert!(looks_like_text("héllo — ok".as_bytes()));
        assert!(!looks_like_text(b"he\x00llo"));
        assert!(!looks_like_text(&[0xFF, 0xFE, 0xFD, 0xFC, 0xFB, 0xFA]));
        // Split UTF-8 at the sniff boundary stays acceptable.
        let mut cut = "abc".as_bytes().to_vec();
        cut.extend_from_slice("日本語".as_bytes());
        cut.truncate(cut.len() - 1);
        assert!(looks_like_text(&cut));
    }

    #[test]
    fn loads_text_image_and_binary() {
        // Text file.
        let text = scratch("note.txt");
        fs::write(&text, "line one\nline two\n").unwrap();
        match load(&text) {
            PreviewContent::Text { text, truncated } => {
                assert!(text.starts_with("line one"));
                assert!(!truncated);
            }
            other => panic!("expected text, got {other:?}"),
        }

        // PNG magic — treated as an image without needing a full decode.
        let png = scratch("pic.png");
        fs::write(&png, [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, 1, 2, 3]).unwrap();
        match load(&png) {
            PreviewContent::Image(image) => {
                assert_eq!(image.format, ImageFormat::Png);
                assert_eq!(image.bytes.len(), 11);
            }
            other => panic!("expected image, got {other:?}"),
        }

        // Binary blob → metadata with a note.
        let bin = scratch("blob.bin");
        fs::write(&bin, [0x00, 0x01, 0x02, 0x00, 0xFF]).unwrap();
        match load(&bin) {
            PreviewContent::Meta { note, is_dir, .. } => {
                assert!(!is_dir);
                assert!(note.unwrap().contains("Binary"));
            }
            other => panic!("expected meta, got {other:?}"),
        }
    }

    #[test]
    fn folder_preview_counts_children() {
        let dir = scratch("folder-count");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("a"), b"x").unwrap();
        fs::write(dir.join("b"), b"y").unwrap();
        match load(&dir) {
            PreviewContent::Meta {
                is_dir,
                items,
                note,
                ..
            } => {
                assert!(is_dir);
                assert_eq!(items, Some(2));
                assert!(note.is_none());
            }
            other => panic!("expected folder meta, got {other:?}"),
        }
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn large_text_is_truncated_with_flag() {
        let big = scratch("big.txt");
        let data = vec![b'a'; (MAX_TEXT_BYTES + 4096) as usize];
        fs::write(&big, &data).unwrap();
        match load(&big) {
            PreviewContent::Text { text, truncated } => {
                assert!(truncated);
                assert_eq!(text.len(), MAX_TEXT_BYTES as usize);
            }
            other => panic!("expected truncated text, got {other:?}"),
        }
        let _ = fs::remove_file(&big);
    }

    #[test]
    fn missing_file_reports_error() {
        let gone = scratch("does-not-exist.txt");
        match load(&gone) {
            PreviewContent::Error(_) => {}
            other => panic!("expected error, got {other:?}"),
        }
    }
}
